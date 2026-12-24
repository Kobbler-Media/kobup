package com.kobup.app.data.repository

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import com.kobup.app.data.JoinMode
import com.kobup.app.data.ShareLinkRef
import com.kobup.app.data.api.ApiFactory
import com.kobup.app.data.api.KobupApi
import com.kobup.app.data.local.PrefsManager
import com.kobup.app.data.joinMode
import com.kobup.app.data.model.CatalogItem
import com.kobup.app.data.model.CreateShareLinkRequest
import com.kobup.app.data.model.CreatedShareLink
import com.kobup.app.data.model.DeviceRegisterRequest
import com.kobup.app.data.model.InstallEventBody
import com.kobup.app.data.model.LatestBySlugResponse
import com.kobup.app.data.model.ShareLink
import com.kobup.app.data.model.SharedApp
import com.google.firebase.FirebaseApp
import com.google.firebase.messaging.FirebaseMessaging
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.suspendCancellableCoroutine
import retrofit2.HttpException
import android.util.Log
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

class AppRepository(private val context: Context) {

    private val prefs = PrefsManager(context)
    private var api: KobupApi? = null

    companion object {
        // Process-wide so a push-triggered SyncWorker refresh reaches screens already on display.
        private val _catalog = MutableStateFlow<List<CatalogItem>>(emptyList())
        val catalog: StateFlow<List<CatalogItem>> = _catalog.asStateFlow()
    }

    suspend fun ensureApi(): KobupApi {
        api?.let { return it }
        val url = prefs.getServerUrl() ?: throw IllegalStateException("No server URL configured")
        val token = prefs.getAuthToken() ?: throw IllegalStateException("No auth token configured")
        return ApiFactory.createApi(url, token).also { api = it }
    }

    fun resetApi() {
        api = null
    }

    suspend fun refreshCatalog(): List<CatalogItem> {
        val items = ensureApi().getCatalog(channel = prefs.getChannel())
        _catalog.value = items
        return items
    }

    suspend fun openShareLink(link: ShareLinkRef): SharedApp {
        val app = ApiFactory.createApi(link.serverUrl, null).getSharedApp(link.token)
        return app.copy(iconUrl = app.iconUrl?.let { app.serverUrl.trimEnd('/') + it })
    }

    suspend fun joinModeFor(app: SharedApp): JoinMode =
        joinMode(prefs.getServerUrl(), prefs.isGuest.first(), app.serverUrl)

    /** Follows a share link and returns its app, or null if this device's catalog lacks it. */
    suspend fun join(app: SharedApp, shareToken: String, deviceName: String, isTv: Boolean): CatalogItem? {
        val mode = joinModeFor(app)
        check(mode != JoinMode.OTHER_SERVER) { "Already connected to another server" }
        if (mode != JoinMode.ALREADY_PAIRED) {
            val guestToken = if (mode == JoinMode.ADD_TO_GUEST) prefs.getAuthToken() else null
            val joined = ApiFactory.createApi(app.serverUrl, guestToken).joinShare(shareToken)
            prefs.saveServerConfig(app.serverUrl, joined.token, guest = true)
            resetApi()
        }
        if (mode == JoinMode.NEW_GUEST) {
            registerDevice(deviceName, isTv)
            try {
                syncPushToken()
            } catch (e: Exception) {
                Log.w("Kobup", "Push token registration failed", e)
            }
        }
        return refreshCatalog().find { it.packageName == app.packageName }
    }

    /** Null when this device may not share: it is a guest, or was paired by someone who isn't an admin. */
    suspend fun getShareLinks(projectId: String): List<ShareLink>? = try {
        ensureApi().getShareLinks(projectId)
    } catch (e: HttpException) {
        if (e.code() == 401 || e.code() == 403) null else throw e
    }

    suspend fun createShareLink(projectId: String, request: CreateShareLinkRequest): CreatedShareLink =
        ensureApi().createShareLink(projectId, request)

    suspend fun deleteShareLink(id: String) {
        val response = ensureApi().deleteShareLink(id)
        if (!response.isSuccessful) throw HttpException(response)
    }

    suspend fun registerDevice(deviceName: String, isTv: Boolean): String {
        val request = DeviceRegisterRequest(
            deviceName = deviceName,
            sdkInt = Build.VERSION.SDK_INT,
            abis = Build.SUPPORTED_ABIS.toList(),
            isTv = isTv,
            kobupVersion = getAppVersion(),
        )
        val response = ensureApi().registerDevice(request)
        prefs.saveDeviceId(response.deviceId)
        return response.deviceId
    }

    suspend fun syncPushToken() {
        if (FirebaseApp.getApps(context).isEmpty()) return
        val token = suspendCancellableCoroutine { cont ->
            FirebaseMessaging.getInstance().token.addOnCompleteListener { task ->
                if (task.isSuccessful) {
                    cont.resume(task.result)
                } else {
                    cont.resumeWithException(task.exception ?: IllegalStateException("FCM token unavailable"))
                }
            }
        }
        registerPushToken(token)
    }

    suspend fun registerPushToken(fcmToken: String) {
        val deviceId = prefs.getDeviceId() ?: return
        ensureApi().registerPushToken(deviceId, mapOf("provider" to "fcm", "token" to fcmToken))
    }

    suspend fun heartbeat() {
        val deviceId = prefs.getDeviceId() ?: return
        ensureApi().heartbeat(deviceId, emptyMap())
    }

    suspend fun getLatestBySlug(slug: String): LatestBySlugResponse {
        val sdkInt = Build.VERSION.SDK_INT
        val abis = Build.SUPPORTED_ABIS.joinToString(",")
        return ensureApi().getLatestBySlug(slug, channel = prefs.getChannel(), sdkInt = sdkInt, abis = abis)
    }

    suspend fun downloadArtifact(artifactId: String) = ensureApi().downloadArtifact(artifactId)

    suspend fun downloadDexMetadata(artifactId: String, minApi: Int) =
        ensureApi().downloadDexMetadata(artifactId, minApi)

    suspend fun reportInstallEvent(
        packageName: String,
        fromVersionCode: Long?,
        toVersionCode: Long?,
        status: String,
        message: String? = null,
    ) {
        val deviceId = prefs.getDeviceId() ?: return
        ensureApi().reportInstallEvent(
            deviceId,
            InstallEventBody(
                packageName = packageName,
                fromVersionCode = fromVersionCode,
                toVersionCode = toVersionCode,
                status = status,
                message = message,
            ),
        )
    }

    fun getInstalledVersion(packageName: String): String? {
        return try {
            val info = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                context.packageManager.getPackageInfo(packageName, PackageManager.PackageInfoFlags.of(0))
            } else {
                @Suppress("DEPRECATION")
                context.packageManager.getPackageInfo(packageName, 0)
            }
            info.versionName
        } catch (_: PackageManager.NameNotFoundException) {
            null
        }
    }

    fun getInstallerPackage(packageName: String): String? = try {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            context.packageManager.getInstallSourceInfo(packageName).installingPackageName
        } else {
            @Suppress("DEPRECATION")
            context.packageManager.getInstallerPackageName(packageName)
        }
    } catch (_: PackageManager.NameNotFoundException) {
        null
    }

    fun getLaunchIntent(packageName: String): Intent? =
        context.packageManager.getLaunchIntentForPackage(packageName)

    fun getInstalledVersionCode(packageName: String): Long? {
        return try {
            val info = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                context.packageManager.getPackageInfo(packageName, PackageManager.PackageInfoFlags.of(0))
            } else {
                @Suppress("DEPRECATION")
                context.packageManager.getPackageInfo(packageName, 0)
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                info.longVersionCode
            } else {
                @Suppress("DEPRECATION")
                info.versionCode.toLong()
            }
        } catch (_: PackageManager.NameNotFoundException) {
            null
        }
    }

    /**
     * Check if a newer version of Kobup itself is available.
     * Returns the LatestBySlugResponse if an update exists, null otherwise.
     */
    suspend fun checkSelfUpdate(): LatestBySlugResponse? {
        return try {
            val latest = getLatestBySlug("kobup")
            val myVersionCode = getInstalledVersionCode(context.packageName) ?: return null
            if (latest.versionCode > myVersionCode) latest else null
        } catch (_: Exception) {
            null
        }
    }

    private fun getAppVersion(): String {
        return try {
            val info = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                context.packageManager.getPackageInfo(context.packageName, PackageManager.PackageInfoFlags.of(0))
            } else {
                @Suppress("DEPRECATION")
                context.packageManager.getPackageInfo(context.packageName, 0)
            }
            info.versionName ?: "unknown"
        } catch (_: Exception) {
            "unknown"
        }
    }
}
