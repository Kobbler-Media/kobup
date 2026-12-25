package com.kobup.app.service.tv

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class TvPairingTest {
    private val tv = FakeTv(tvCertificate)
    private val phone = phoneCertificate.identity

    @After
    fun close() = tv.close()

    private fun open(link: String) = TvRemote.open(tv.address, phone, link, tv.remotePort)

    private fun startPairing() = TvPairing.start(tv.address, phone, tv.pairingPort)

    @Test
    fun `a TV opens links once the code on its screen was entered`() {
        assertThrows(NotPairedException::class.java) { open("market://a") }

        val code = tv.codeFor(phone.certificate)
        startPairing().use { pairing ->
            for (wrong in listOf("", "12", "zzzzzz", "+1+1+1", code.dropLast(1) + if (code.endsWith("0")) "1" else "0")) {
                assertFalse(wrong, pairing.finish(wrong))
            }
            assertTrue(pairing.finish(code.lowercase()))
        }

        val long = "downloader://" + "a".repeat(200)
        open("market://a")
        open(long)
        assertEquals(listOf("market://a", long), tv.openedLinks)
    }

    @Test
    fun `a TV that never announces its start still opens links`() {
        tv.trust(phone.certificate)
        tv.features = FakeTv.ALL_FEATURES - 32
        open("market://a")
        assertEquals(listOf("market://a"), tv.openedLinks)
    }

    @Test
    fun `a refusal to pair is reported`() {
        tv.refusePairing = true
        val error = assertThrows(TvException::class.java) { startPairing() }
        assertEquals("The TV refused to pair", error.message)
    }

    @Test
    fun `a TV without link support is reported`() {
        tv.trust(phone.certificate)
        tv.features = 0x3
        val error = assertThrows(TvException::class.java) { open("market://a") }
        assertEquals("This TV can't open links from a phone", error.message)
    }

    @Test
    fun `links to the server's Kobup`() {
        for (server in listOf("https://kobup.example.com", "https://kobup.example.com/", "http://kobup.example.com")) {
            assertEquals(
                "downloader://kobup.example.com/api/v1/projects/kobup/latest/download",
                kobupDownloadLink(server),
            )
            assertEquals("kobup.example.com/tv", kobupShortAddress(server))
        }
    }

    private companion object {
        val tvCertificate = TestCertificate.create("tv")
        val phoneCertificate = TestCertificate.create("phone")
    }
}
