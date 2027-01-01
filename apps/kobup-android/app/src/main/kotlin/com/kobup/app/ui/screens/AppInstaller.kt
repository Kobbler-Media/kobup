package com.kobup.app.ui.screens

import android.content.Context
import android.content.pm.PackageInstaller
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.platform.LocalContext
import com.kobup.app.data.model.CatalogItem
import com.kobup.app.data.model.LatestBySlugResponse
import com.kobup.app.data.repository.AppRepository
import com.kobup.app.service.InstallResult
import com.kobup.app.service.InstallService
import com.kobup.app.service.Uninstaller
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.withContext

enum class InstallState {
    IDLE,
    FETCHING,     // Waiting for the server to have the version
    DOWNLOADING,
    WAITING,      // Another app has Android's attention
    INSTALLING,   // Handed to Android, which may be asking the user
    UNINSTALLING,
    ERROR,
}

// Errors outlive the screen that caused them, so one only stands while it is about the latest version.
fun visibleInstallState(state: InstallState, attemptedVersionCode: Long?, latestVersionCode: Long?): InstallState =
    if (state == InstallState.ERROR && attemptedVersionCode != latestVersionCode) InstallState.IDLE else state

/** Process-wide, so installs carry on while the user scrolls, changes screen or starts another. */
object AppInstallers {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val installers = mutableMapOf<String, AppInstaller>()

    /** Android asks about one app at a time; a second dialog would cover the first. */
    val androidsTurn = Mutex()

    fun of(context: Context, packageName: String): AppInstaller =
        installers.getOrPut(packageName) { AppInstaller(context.applicationContext, scope, packageName) }

    suspend fun awaitOthers(installer: AppInstaller) {
        snapshotFlow { installers.values.none { it !== installer && it.busy } }.first { it }
    }
}

/** Installs and uninstalls one app, one thing at a time. */
class AppInstaller(
    private val context: Context,
    private val scope: CoroutineScope,
    private val packageName: String,
) {
    private val installService = InstallService(context)
    private val uninstaller = Uninstaller(context)
    private val isSelf = packageName == context.packageName
    private var lastAttempt: () -> Unit = {}
    private var job: Job? = null

    // Not kept: a repository holds on to the sign-in it first used.
    private val repo get() = AppRepository(context)

    var state by mutableStateOf(InstallState.IDLE)
        private set
    var progress by mutableFloatStateOf(0f)
        private set
    var errorMessage by mutableStateOf("")
        private set
    private var attemptedVersionCode: Long? = null

    /** An older version waiting for the user to agree to lose the app's data for it. */
    var downgrade by mutableStateOf<LatestBySlugResponse?>(null)
        private set

    val busy: Boolean
        get() = state != InstallState.IDLE && state != InstallState.ERROR

    fun install(item: CatalogItem, resolve: suspend () -> LatestBySlugResponse) = attempt {
        attemptedVersionCode = item.latestVersion?.versionCode
        state = InstallState.FETCHING
        val version = resolve()
        attemptedVersionCode = version.versionCode
        val installed = repo.getInstalled(packageName)
        if (installed == null || version.versionCode >= installed.code) {
            download(item, version, uninstallFirst = false)
        } else if (isSelf) {
            error("Kobup can't replace itself with an older version. Uninstall it and install the older APK instead.")
        } else {
            downgrade = version
            state = InstallState.IDLE
        }
    }

    fun installLatest(item: CatalogItem) = install(item) { repo.getLatestBySlug(item.slug) }

    fun confirmDowngrade(item: CatalogItem) {
        val version = downgrade ?: return
        downgrade = null
        attempt { download(item, version, uninstallFirst = true) }
    }

    fun cancelDowngrade() {
        downgrade = null
    }

    fun uninstall() = attempt {
        val turn = Any()
        try {
            awaitTurn(turn)
            state = InstallState.UNINSTALLING
            uninstaller.uninstall(packageName)
            state = InstallState.IDLE
        } finally {
            endTurn(turn)
        }
    }

    fun retry() = lastAttempt()

    fun cancel() {
        // A downgrade that has uninstalled the app has to put the older version in.
        if (state == InstallState.UNINSTALLING && repo.getInstalled(packageName) == null) return
        job?.cancel()
        installService.abandonStaleSessions(packageName)
        state = InstallState.IDLE
    }

    fun latestIs(versionCode: Long?) {
        state = visibleInstallState(state, attemptedVersionCode, versionCode)
    }

    private fun attempt(action: suspend () -> Unit) {
        if (busy) return
        lastAttempt = { attempt(action) }
        job = scope.launch {
            try {
                action()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                ensureActive()
                errorMessage = e.message ?: "Install failed"
                state = InstallState.ERROR
            }
        }
    }

    private suspend fun awaitTurn(turn: Any) {
        if (AppInstallers.androidsTurn.tryLock(turn)) return
        state = InstallState.WAITING
        AppInstallers.androidsTurn.lock(turn)
    }

    private fun endTurn(turn: Any) {
        if (AppInstallers.androidsTurn.holdsLock(turn)) AppInstallers.androidsTurn.unlock(turn)
    }

    private suspend fun download(item: CatalogItem, version: LatestBySlugResponse, uninstallFirst: Boolean) {
        val repo = repo
        val installed = repo.getInstalled(packageName)
        val turn = Any()
        state = InstallState.DOWNLOADING
        progress = 0f
        try {
            val result = installService.downloadAndInstall(
                repo = repo,
                packageName = packageName,
                from = installed,
                to = version,
                onProgress = { progress = it },
                hold = version.versionCode < (item.latestVersion?.versionCode ?: 0),
                beforeCommit = {
                    withContext(Dispatchers.Main) {
                        if (isSelf) {
                            // Replacing our own APK ends this process, and every other install with it.
                            state = InstallState.WAITING
                            AppInstallers.awaitOthers(this@AppInstaller)
                        }
                        awaitTurn(turn)
                        // Last, so a download that fails leaves the app as it was.
                        if (uninstallFirst && repo.getInstalled(packageName) != null) {
                            state = InstallState.UNINSTALLING
                            check(uninstaller.uninstall(packageName)) { "${item.name} was not uninstalled, so nothing changed." }
                        }
                        state = InstallState.INSTALLING
                    }
                },
            )
            finish(result.await())
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            currentCoroutineContext().ensureActive()
            scope.launch {
                runCatching {
                    repo.reportInstallEvent(packageName, installed?.code, version.versionCode, "error", e.message)
                }
            }
            throw e
        } finally {
            endTurn(turn)
        }
    }

    private fun finish(result: InstallResult) {
        when (result.status) {
            PackageInstaller.STATUS_SUCCESS, PackageInstaller.STATUS_FAILURE_ABORTED -> state = InstallState.IDLE
            else -> {
                errorMessage = result.message ?: "Install failed (status ${result.status})"
                state = InstallState.ERROR
            }
        }
    }
}

@Composable
fun rememberAppInstaller(packageName: String): AppInstaller {
    val context = LocalContext.current
    return remember(packageName) { AppInstallers.of(context, packageName) }
}
