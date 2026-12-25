package com.kobup.app.service.tv

const val DOWNLOADER_STORE_LINK = "market://details?id=com.esaba.downloader"

/** Has the Downloader app fetch and install the server's current Kobup. */
fun kobupDownloadLink(serverUrl: String): String =
    "downloader://${withoutScheme(serverUrl)}/api/v1/projects/kobup/latest/download"

/** The same download, short enough to type on a TV. */
fun kobupShortAddress(serverUrl: String): String = "${withoutScheme(serverUrl)}/tv"

private fun withoutScheme(url: String) = url.substringAfter("://").trimEnd('/')
