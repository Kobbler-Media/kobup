package com.kobup.app.service.tv

import java.net.InetAddress

/** The network services a TV may offer that Kobup can use to get onto it. */
enum class TvService(val type: String) {
    REMOTE("_androidtvremote2._tcp"),
    NETWORK_ADB("_adb._tcp"),
    WIRELESS_ADB("_adb-tls-connect._tcp"),

    /** Only while the TV shows a pairing code. */
    WIRELESS_ADB_PAIRING("_adb-tls-pairing._tcp"),
}

data class FoundService(val service: TvService, val name: String, val address: InetAddress, val port: Int)

data class Tv(
    val name: String,
    val address: InetAddress,
    val remote: Boolean = false,
    val networkAdbPort: Int? = null,
    /** More than one when the TV still announces a port it has stopped using. */
    val wirelessAdbPorts: List<Int> = emptyList(),
    val pairingPort: Int? = null,
) {
    companion object {
        const val DEFAULT_ADB_PORT = 5555
    }
}

/** Phones offer ADB too, so only what can be controlled like a TV counts as one. */
fun tvsAmong(services: Collection<FoundService>): List<Tv> =
    services.groupBy { it.address }.mapNotNull { (address, offered) ->
        fun ports(service: TvService) = offered.filter { it.service == service }.map { it.port }.distinct()
        val name = offered.firstOrNull { it.service == TvService.REMOTE }?.name ?: return@mapNotNull null
        Tv(
            name = name,
            address = address,
            remote = true,
            networkAdbPort = ports(TvService.NETWORK_ADB).firstOrNull(),
            wirelessAdbPorts = ports(TvService.WIRELESS_ADB),
            pairingPort = ports(TvService.WIRELESS_ADB_PAIRING).lastOrNull(),
        )
    }.sortedBy { it.name.lowercase() }
