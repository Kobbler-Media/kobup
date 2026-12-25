package com.kobup.app.data.model

import kotlinx.serialization.Serializable

/** What is on this device. */
data class InstalledVersion(val name: String, val code: Long)

/** A version the server can offer. The code is unknown while the APK is still only on GitHub. */
@Serializable
data class AppVersion(
    val id: String,
    val versionName: String,
    val versionCode: Long? = null,
    val publishedAt: String? = null,
    val releaseNotes: String? = null,
    val prerelease: Boolean = false,
)

/** `download` is set once `status` is "ready"; until then the server is still fetching the APK. */
@Serializable
data class VersionDownload(val status: String, val download: LatestBySlugResponse? = null)
