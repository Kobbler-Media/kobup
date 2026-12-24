package com.kobup.app.data.model

import kotlinx.serialization.Serializable

/** What a share link leads to. */
@Serializable
data class SharedApp(
    val name: String,
    val description: String,
    val packageName: String,
    val iconUrl: String? = null,
    val updates: Boolean,
    val serverUrl: String,
    val release: SharedRelease? = null,
)

@Serializable
data class SharedRelease(val versionName: String)

@Serializable
data class JoinResponse(val token: String)

@Serializable
data class ShareLink(
    val id: String,
    val name: String,
    val channel: String,
    val versionName: String? = null,
    val devices: Long,
    val expiresAt: String? = null,
)

@Serializable
data class CreateShareLinkRequest(
    val name: String,
    val channel: String,
    val versionCode: Long?,
    val expiresInDays: Int?,
)

@Serializable
data class CreatedShareLink(val id: String, val url: String)
