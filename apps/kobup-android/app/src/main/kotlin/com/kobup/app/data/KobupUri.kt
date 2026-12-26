package com.kobup.app.data

import java.net.URI
import java.net.URISyntaxException
import java.net.URLDecoder

internal fun parseUri(text: String): URI? = try {
    URI(text.trim())
} catch (_: URISyntaxException) {
    null
}

/** The server a kobup:// link is for. */
internal fun URI.serverParameter(): String? =
    rawQuery.orEmpty().split('&')
        .firstOrNull { it.startsWith("server=") }
        ?.let { URLDecoder.decode(it.removePrefix("server="), "UTF-8") }
        ?.takeIf { it.startsWith("https://") || it.startsWith("http://") }
        ?.trimEnd('/')
