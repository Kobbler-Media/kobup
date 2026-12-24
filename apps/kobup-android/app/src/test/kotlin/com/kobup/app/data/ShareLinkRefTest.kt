package com.kobup.app.data

import org.junit.Assert.assertEquals
import org.junit.Test

class ShareLinkRefTest {

    @Test
    fun parseCases() {
        val link = ShareLinkRef("https://kobup.example.com", "abc123")
        listOf(
            "https://kobup.example.com/share/abc123" to link,
            "  https://kobup.example.com/share/abc123/\n" to link,
            "https://example.com/kobup/share/abc123" to ShareLinkRef("https://example.com/kobup", "abc123"),
            "http://10.0.0.2:8080/share/abc123" to ShareLinkRef("http://10.0.0.2:8080", "abc123"),
            "kobup://share/abc123?server=https%3A%2F%2Fkobup.example.com" to link,
            "kobup://share/abc123?server=https%3A%2F%2Fkobup.example.com%2F" to link,
            "kobup://share/abc123" to null,
            "kobup://share/abc123?server=file%3A%2F%2Fx" to null,
            "https://kobup.example.com/projects/abc123" to null,
            "https://kobup.example.com/share/" to null,
            "https://kobup.example.com/share/../admin" to null,
            "have a look at this" to null,
            "" to null,
        ).forEach { (text, expected) -> assertEquals(text, expected, ShareLinkRef.parse(text)) }
    }

    @Test
    fun theStringFormParsesBack() {
        val link = ShareLinkRef("http://10.0.0.2:8080", "abc123")
        assertEquals(link, ShareLinkRef.parse(link.toString()))
    }

    @Test
    fun joinModeCases() {
        val server = "https://a.example.com"
        assertEquals(JoinMode.NEW_GUEST, joinMode(null, isGuest = false, server))
        assertEquals(JoinMode.ADD_TO_GUEST, joinMode("$server/", isGuest = true, server))
        assertEquals(JoinMode.ALREADY_PAIRED, joinMode(server, isGuest = false, server))
        assertEquals(JoinMode.OTHER_SERVER, joinMode("https://b.example.com", isGuest = true, server))
        assertEquals(JoinMode.OTHER_SERVER, joinMode("https://b.example.com", isGuest = false, server))
    }
}
