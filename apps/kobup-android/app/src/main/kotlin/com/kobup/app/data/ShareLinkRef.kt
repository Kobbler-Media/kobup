package com.kobup.app.data

import java.net.URI
import java.net.URISyntaxException
import java.net.URLDecoder

/** A share link as received: a web address, or the kobup:// form the share page opens us with. */
data class ShareLinkRef(val serverUrl: String, val token: String) {
    override fun toString(): String = "$serverUrl/share/$token"

    companion object {
        private val TOKEN = Regex("[A-Za-z0-9]+")

        fun parse(text: String): ShareLinkRef? {
            val uri = try {
                URI(text.trim())
            } catch (_: URISyntaxException) {
                return null
            }
            return when (uri.scheme?.lowercase()) {
                "kobup" -> {
                    val server = uri.rawQuery.orEmpty().split('&')
                        .firstOrNull { it.startsWith("server=") }
                        ?.let { URLDecoder.decode(it.removePrefix("server="), "UTF-8") }
                    if (uri.host != "share" || server == null || !isWebAddress(server)) return null
                    of(server, uri.path.trim('/'))
                }
                "http", "https" -> {
                    val path = uri.path.trimEnd('/')
                    if (uri.host == null || "/share/" !in path) return null
                    val prefix = path.substringBeforeLast("/share/")
                    of("${uri.scheme}://${uri.rawAuthority}$prefix", path.substringAfterLast("/share/"))
                }
                else -> null
            }
        }

        private fun of(server: String, token: String): ShareLinkRef? =
            if (TOKEN.matches(token)) ShareLinkRef(server.trimEnd('/'), token) else null

        private fun isWebAddress(server: String): Boolean =
            server.startsWith("https://") || server.startsWith("http://")
    }
}

/** What following a share link means for a device, given the server it is already connected to. */
enum class JoinMode { NEW_GUEST, ADD_TO_GUEST, ALREADY_PAIRED, OTHER_SERVER }

fun joinMode(currentServer: String?, isGuest: Boolean, linkServer: String): JoinMode = when {
    currentServer.isNullOrBlank() -> JoinMode.NEW_GUEST
    !currentServer.trimEnd('/').equals(linkServer.trimEnd('/'), ignoreCase = true) -> JoinMode.OTHER_SERVER
    isGuest -> JoinMode.ADD_TO_GUEST
    else -> JoinMode.ALREADY_PAIRED
}
