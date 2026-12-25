package com.kobup.app.ui.screens

import android.content.Context
import android.content.pm.PackageInstaller
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import com.kobup.app.data.model.CatalogItem
import com.kobup.app.data.model.LatestBySlugResponse
import com.kobup.app.data.repository.AppRepository
import com.kobup.app.service.InstallResult
import com.kobup.app.service.InstallResultReceiver
import com.kobup.app.service.InstallService
import com.kobup.app.service.Uninstaller
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

enum class InstallState {
    IDLE,
    FETCHING,     // Waiting for the server to have the version
    DOWNLOADING,
    SUCCESS,      // Download done, PackageInstaller launched, waiting for result
    INSTALLED,    // PackageInstaller confirmed success
    ERROR,
}

// The screen can sit in the back stack across a release, so a finished outcome only
// stands while it still refers to the latest version.
fun visibleInstallState(state: InstallState, attemptedVersionCode: Long?, latestVersionCode: Long?): InstallState =
    when (state) {
        InstallState.INSTALLED, InstallState.ERROR ->
            if (attemptedVersionCode == latestVersionCode) state else InstallState.IDLE
        else -> state
    }

/** Installs versions of one app, one at a time. */
class AppInstaller(
    private val context: Context,
    private val scope: CoroutineScope,
    private val repo: AppRepository,
    private val packageName: String,
) {
    private val installService = InstallService(context)
    private val uninstaller = Uninstaller(context)
    private var lastAttempt: () -> Unit = {}

    var state by mutableStateOf(InstallState.IDLE)
        private set
    var progress by mutableFloatStateOf(0f)
        private set
    var errorMessage by mutableStateOf("")
        private set
    var attemptedVersionCode by mutableStateOf<Long?>(null)
        private set

    /** An older version waiting for the user to agree to lose the app's data for it. */
    var downgrade by mutableStateOf<LatestBySlugResponse?>(null)
        private set

    val busy: Boolean
        get() = state == InstallState.FETCHING || state == InstallState.DOWNLOADING || state == InstallState.SUCCESS

    fun install(item: CatalogItem, resolve: suspend () -> LatestBySlugResponse) = attempt {
        state = InstallState.FETCHING
        val version = resolve()
        attemptedVersionCode = version.versionCode
        val installed = repo.getInstalled(packageName)
        if (installed == null || version.versionCode >= installed.code) {
            download(item, version, uninstallFirst = false)
        } else if (packageName == context.packageName) {
            error("Kobup can't replace itself with an older version. Uninstall it and install the older APK instead.")
        } else {
            downgrade = version
            state = InstallState.IDLE
        }
    }

    fun confirmDowngrade(item: CatalogItem) {
        val version = downgrade ?: return
        downgrade = null
        attempt { download(item, version, uninstallFirst = true) }
    }

    fun cancelDowngrade() {
        downgrade = null
    }

    fun retry() = lastAttempt()

    fun latestIs(versionCode: Long?) {
        state = visibleInstallState(state, attemptedVersionCode, versionCode)
    }

    fun onResult(result: InstallResult) {
        if (state != InstallState.SUCCESS || result.packageName != packageName) return
        if (result.status == PackageInstaller.STATUS_SUCCESS) {
            state = InstallState.INSTALLED
        } else {
            errorMessage = result.message ?: "Install failed (status ${result.status})"
            state = InstallState.ERROR
        }
        InstallResultReceiver.clear()
    }

    private fun attempt(action: suspend () -> Unit) {
        lastAttempt = { attempt(action) }
        scope.launch {
            try {
                action()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                errorMessage = e.message ?: "Install failed"
                state = InstallState.ERROR
            }
        }
    }

    private suspend fun download(item: CatalogItem, version: LatestBySlugResponse, uninstallFirst: Boolean) {
        val installed = repo.getInstalled(packageName)
        state = InstallState.DOWNLOADING
        progress = 0f
        try {
            installService.downloadAndInstall(
                repo = repo,
                packageName = packageName,
                from = installed,
                to = version,
                onProgress = { progress = it },
                hold = version.versionCode < (item.latestVersion?.versionCode ?: 0),
                // Last, so a download that fails leaves the app as it was.
                beforeCommit = {
                    if (uninstallFirst && repo.getInstalled(packageName) != null) {
                        check(uninstaller.uninstall(packageName)) { "${item.name} was not uninstalled, so nothing changed." }
                    }
                },
            )
            state = InstallState.SUCCESS
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            scope.launch {
                runCatching {
                    repo.reportInstallEvent(packageName, installed?.code, version.versionCode, "error", e.message)
                }
            }
            throw e
        }
    }
}

@Composable
fun rememberAppInstaller(item: CatalogItem, repo: AppRepository): AppInstaller {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val installer = remember(item.packageName) { AppInstaller(context, scope, repo, item.packageName) }

    val result by InstallResultReceiver.lastResult.collectAsState()
    LaunchedEffect(result, installer.state) { result?.let(installer::onResult) }
    return installer
}
