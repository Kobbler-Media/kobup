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
import com.kobup.app.data.local.VersionHistory
import com.kobup.app.data.joinMode
import com.kobup.app.data.model.AppVersion
import com.kobup.app.data.model.ApproveDeviceRequest
import com.kobup.app.data.model.CatalogItem
import com.kobup.app.data.model.CreateShareLinkRequest
import com.kobup.app.data.model.CreatedShareLink
import com.kobup.app.data.model.DeviceRegisterRequest
import com.kobup.app.data.model.InstallEventBody
import com.kobup.app.data.model.InstalledVersion
import com.kobup.app.data.model.LatestBySlugResponse
import com.kobup.app.data.model.ShareLink
import com.kobup.app.data.model.SharedApp
import androidx.core.content.pm.PackageInfoCompat
import com.google.firebase.FirebaseApp
import com.google.firebase.messaging.FirebaseMessaging
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import retrofit2.HttpException
import android.util.Log
import java.io.File
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlin.time.Duration.Companion.seconds

/** The server no longer accepts this device's sign-in. */
class SignedOutException : Exception("This device was signed out")

class AppRepository(private val context: Context) {

    private val prefs = PrefsManager(context)
    private val history = VersionHistory(context)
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
        val items = try {
            ensureApi().getCatalog(channel = prefs.getChannel())
        } catch (e: HttpException) {
            if (e.code() != 401) throw e
            _catalog.value = emptyList()
            throw SignedOutException()
        }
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
    suspend fun join(app: SharedApp, shareToken: String): CatalogItem? {
        val mode = joinModeFor(app)
        check(mode != JoinMode.OTHER_SERVER) { "Already connected to another server" }
        if (mode != JoinMode.ALREADY_PAIRED) {
            val guestToken = if (mode == JoinMode.ADD_TO_GUEST) prefs.getAuthToken() else null
            val joined = ApiFactory.createApi(app.serverUrl, guestToken).joinShare(shareToken)
            // A guest that was removed in the meantime comes back as a new one.
            if (joined.token != guestToken) {
                prefs.saveServerConfig(app.serverUrl, joined.token, guest = true)
                resetApi()
                registerDevice()
                try {
                    syncPushToken()
                } catch (e: Exception) {
                    Log.w("Kobup", "Push token registration failed", e)
                }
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

    suspend fun registerDevice(): String {
        val request = DeviceRegisterRequest(
            deviceName = Build.MODEL,
            sdkInt = Build.VERSION.SDK_INT,
            abis = Build.SUPPORTED_ABIS.toList(),
            isTv = context.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK),
            kobupVersion = getInstalled(context.packageName)?.name ?: "unknown",
        )
        val response = ensureApi().registerDevice(request)
        prefs.saveDeviceId(response.deviceId)
        return response.deviceId
    }

    /** Signs in the device showing [pin], as whoever paired this one. */
    suspend fun approveDevice(pin: String) {
        val server = checkNotNull(prefs.getServerUrl())
        val response = ensureApi().approveDevice(ApproveDeviceRequest(pin, server))
        if (response.isSuccessful) return
        throw IllegalStateException(
            when (response.code()) {
                401 -> "This phone was signed out, so it can't sign in another device"
                404 -> "No device is showing that PIN. It may have changed."
                409 -> "That PIN was already used"
                else -> response.errorBody()?.string()?.takeIf { it.isNotBlank() } ?: response.message()
            },
        )
    }

    suspend fun downloadKobup(target: File) = withContext(Dispatchers.IO) {
        ensureApi().downloadLatest("kobup").use { body ->
            target.outputStream().use { body.byteStream().copyTo(it) }
        }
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
        try {
            ensureApi().heartbeat(deviceId, emptyMap())
        } catch (e: HttpException) {
            // Taken off the server's list without being signed out.
            if (e.code() != 404) throw e
            registerDevice()
        }
    }

    suspend fun getLatestBySlug(slug: String): LatestBySlugResponse {
        val sdkInt = Build.VERSION.SDK_INT
        val abis = Build.SUPPORTED_ABIS.joinToString(",")
        return ensureApi().getLatestBySlug(slug, channel = prefs.getChannel(), sdkInt = sdkInt, abis = abis)
    }

    suspend fun getVersions(slug: String): List<AppVersion> =
        ensureApi().getVersions(slug, prefs.getChannel())

    /** Waits for the server to have the version, which it may first have to get from GitHub. */
    suspend fun awaitVersion(slug: String, id: String): LatestBySlugResponse {
        while (true) {
            val version = try {
                ensureApi().getVersion(
                    slug,
                    id,
                    channel = prefs.getChannel(),
                    sdkInt = Build.VERSION.SDK_INT,
                    abis = Build.SUPPORTED_ABIS.joinToString(","),
                )
            } catch (e: HttpException) {
                val reason = e.response()?.errorBody()?.string()?.takeIf { it.isNotBlank() }
                throw IllegalStateException(reason ?: e.message(), e)
            }
            version.download?.let { return it }
            delay(2.seconds)
        }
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

    fun getInstalled(packageName: String): InstalledVersion? {
        val info = try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                context.packageManager.getPackageInfo(packageName, PackageManager.PackageInfoFlags.of(0))
            } else {
                @Suppress("DEPRECATION")
                context.packageManager.getPackageInfo(packageName, 0)
            }
        } catch (_: PackageManager.NameNotFoundException) {
            return null
        }
        return InstalledVersion(info.versionName.orEmpty(), PackageInfoCompat.getLongVersionCode(info))
    }

    fun isHeld(packageName: String): Boolean = history.isHeld(packageName, getInstalled(packageName))

    /** The version the last update to what is installed now replaced. */
    fun getPreviousVersion(packageName: String): InstalledVersion? = history.previous(packageName)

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

    /**
     * Check if a newer version of Kobup itself is available.
     * Returns the LatestBySlugResponse if an update exists, null otherwise.
     */
    suspend fun checkSelfUpdate(): LatestBySlugResponse? {
        return try {
            val latest = getLatestBySlug("kobup")
            val myVersionCode = getInstalled(context.packageName)?.code ?: return null
            if (latest.versionCode > myVersionCode) latest else null
        } catch (_: Exception) {
            null
        }
    }
}
