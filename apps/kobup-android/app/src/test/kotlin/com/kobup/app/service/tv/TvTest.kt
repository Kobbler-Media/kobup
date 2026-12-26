package com.kobup.app.service.tv

import org.junit.Assert.assertEquals
import org.junit.Test
import java.net.InetAddress

class TvTest {
    private val living = InetAddress.getByName("10.0.0.57")
    private val projector = InetAddress.getByName("10.0.0.178")
    private val phone = InetAddress.getByName("10.0.0.185")

    @Test
    fun `what each TV offers is gathered by address, and phones are left out`() {
        val tvs = tvsAmong(
            listOf(
                FoundService(TvService.WIRELESS_ADB, "adb-phone", phone, 37111),
                FoundService(TvService.REMOTE, "Projector TV", projector, 6466),
                FoundService(TvService.WIRELESS_ADB, "adb-a", projector, 42307),
                FoundService(TvService.WIRELESS_ADB_PAIRING, "adb-a", projector, 40001),
                FoundService(TvService.NETWORK_ADB, "adb-b", living, 5555),
                FoundService(TvService.WIRELESS_ADB, "adb-b", living, 34841),
                FoundService(TvService.WIRELESS_ADB, "adb-b (2)", living, 42829),
                FoundService(TvService.REMOTE, "Living room TV", living, 6466),
            ),
        )
        assertEquals(
            listOf(
                Tv("Living room TV", living, remote = true, networkAdbPort = 5555, wirelessAdbPorts = listOf(34841, 42829)),
                Tv("Projector TV", projector, remote = true, wirelessAdbPorts = listOf(42307), pairingPort = 40001),
            ),
            tvs,
        )
    }
}
