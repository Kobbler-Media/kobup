package com.kobup.app.service

import org.junit.Assert.assertEquals
import org.junit.Test

class PinApprovalUrlTest {
    @Test
    fun linksToTheServerWithThePinFilledIn() {
        for (server in listOf("https://kobup.example", "https://kobup.example/")) {
            assertEquals(
                "https://kobup.example/pin-login?type=device&pin=K7M2",
                pinApprovalUrl(server, "K7M2"),
            )
        }
    }
}
