package com.kobup.app.data

import java.net.URLEncoder

/** A sign-in a phone already approved, handed to Kobup on the TV it is setting up. */
data class PairLink(val serverUrl: String, val pin: String) {
    override fun toString(): String = "kobup://pair/$pin?server=${URLEncoder.encode(serverUrl, "UTF-8")}"

    companion object {
        private val PIN = Regex("[A-Za-z0-9]{4,32}")

        fun parse(text: String): PairLink? {
            val uri = parseUri(text) ?: return null
            if (uri.scheme?.lowercase() != "kobup" || uri.host != "pair") return null
            val pin = uri.path.trim('/')
            return PairLink(uri.serverParameter() ?: return null, pin).takeIf { PIN.matches(pin) }
        }
    }
}
