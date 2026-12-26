package com.kobup.app.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PairLinkTest {
    @Test
    fun `survives being sent as a link`() {
        for (server in listOf("https://kobup.example.com", "http://10.0.0.2:8080", "https://example.com/kobup")) {
            val link = PairLink(server, "Z8JE6RCC1R")
            assertEquals(link, PairLink.parse(link.toString()))
        }
    }

    @Test
    fun `anything else is not a sign-in`() {
        for (text in listOf(
            "",
            "https://kobup.example.com/pair/ABCD12?server=https%3A%2F%2Fkobup.example.com",
            "kobup://share/ABCD12?server=https%3A%2F%2Fkobup.example.com",
            "kobup://pair/ABCD12",
            "kobup://pair/ABCD12?server=ftp%3A%2F%2Fkobup.example.com",
            "kobup://pair/?server=https%3A%2F%2Fkobup.example.com",
            "kobup://pair/AB-CD?server=https%3A%2F%2Fkobup.example.com",
        )) {
            assertNull(text, PairLink.parse(text))
        }
    }
}
