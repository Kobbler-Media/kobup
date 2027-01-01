package com.kobup.app.service

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.util.Log
import com.kobup.app.data.model.InstalledVersion
import com.kobup.app.data.model.LatestBySlugResponse
import com.kobup.app.data.repository.AppRepository
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.job
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import java.io.OutputStream
import java.util.concurrent.TimeUnit

private val GENTLE_UPDATE_TIMEOUT_MS = TimeUnit.DAYS.toMillis(1)

class InstallService(private val context: Context) {

    /** Returns once the install is handed to Android, with the outcome it will report. */
    suspend fun downloadAndInstall(
        repo: AppRepository,
        packageName: String,
        from: InstalledVersion?,
        to: LatestBySlugResponse,
        onProgress: (Float) -> Unit,
        background: Boolean = false,
        hold: Boolean = false,
        beforeCommit: suspend () -> Unit = {},
    ): Deferred<InstallResult> = withContext(Dispatchers.IO) {
        val job = coroutineContext.job
        // The profile only spares ART the JIT warm-up, so an install goes ahead without it.
        val profile = to.dexMetadata?.let { dm ->
            runCatching { DexMetadata(repo.downloadDexMetadata(to.artifactId, dm.minApi).bytes(), dm.sha256) }
                .onFailure { Log.w("Kobup", "installing without the baseline profile", it) }
                .getOrNull()
        }
        val body = repo.downloadArtifact(to.artifactId)
        val totalBytes = body.contentLength()

        val installer = context.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
        if (totalBytes > 0) params.setSize(totalBytes)
        params.setAppPackageName(packageName)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        val sessionId = installer.createSession(params)
        val statusReceiver = commitIntent(sessionId, packageName, from, to.versionCode, background, hold).intentSender
        val commit: (PackageInstaller.Session) -> Unit =
            if (background && Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                { _ ->
                    installer.commitSessionAfterInstallConstraintsAreMet(
                        sessionId,
                        statusReceiver,
                        PackageInstaller.InstallConstraints.GENTLE_UPDATE,
                        GENTLE_UPDATE_TIMEOUT_MS,
                    )
                }
            } else {
                {
                    runBlocking(job) { beforeCommit() }
                    it.commit(statusReceiver)
                }
            }

        val result = PendingInstalls.expect(sessionId)
        try {
            body.byteStream().use { input ->
                writeApkToSession(
                    session = PlatformInstallSession(installer.openSession(sessionId), commit),
                    source = input,
                    totalBytes = totalBytes,
                    expectedSha256 = to.sha256,
                    dexMetadata = profile,
                    onProgress = {
                        job.ensureActive()
                        onProgress(it)
                    },
                )
            }
        } catch (t: Throwable) {
            PendingInstalls.forget(sessionId)
            throw t
        }
        result
    }

    // A session left waiting on the user or on install constraints keeps its staged APK on /data,
    // so a retry replaces it rather than piling up another copy.
    fun abandonStaleSessions(packageName: String) {
        val installer = context.packageManager.packageInstaller
        installer.mySessions
            .filter { it.appPackageName == packageName }
            .forEach { runCatching { installer.abandonSession(it.sessionId) } }
    }

    private fun commitIntent(
        sessionId: Int,
        packageName: String,
        from: InstalledVersion?,
        toVersionCode: Long,
        background: Boolean,
        hold: Boolean,
    ): PendingIntent {
        val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        } else {
            PendingIntent.FLAG_UPDATE_CURRENT
        }
        val intent = Intent(context, InstallResultReceiver::class.java)
            .putExtra(InstallResultReceiver.EXTRA_BACKGROUND, background)
            .putExtra(InstallResultReceiver.EXTRA_PACKAGE, packageName)
            .putExtra(InstallResultReceiver.EXTRA_HOLD, hold)
            .putExtra(InstallResultReceiver.EXTRA_FROM_VERSION, from?.code ?: -1)
            .putExtra(InstallResultReceiver.EXTRA_FROM_NAME, from?.name)
            .putExtra(InstallResultReceiver.EXTRA_TO_VERSION, toVersionCode)
        return PendingIntent.getBroadcast(context, sessionId, intent, flags)
    }
}

private class PlatformInstallSession(
    private val session: PackageInstaller.Session,
    private val commit: (PackageInstaller.Session) -> Unit,
) : ApkInstallSession {
    override fun openWrite(name: String, offset: Long, length: Long): OutputStream =
        session.openWrite(name, offset, length)

    override fun fsync(output: OutputStream) = session.fsync(output)
    override fun commit() = commit(session)
    override fun abandon() = session.abandon()
    override fun close() = session.close()
}
