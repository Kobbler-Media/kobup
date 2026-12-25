package com.kobup.app.service.tv

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import java.net.Inet4Address
import java.net.InetAddress
import kotlin.coroutines.resume

private const val SERVICE_TYPE = "_androidtvremote2._tcp"

data class Tv(val name: String, val address: InetAddress)

/** The Android TVs on this network, as they come and go. */
fun discoverTvs(context: Context): Flow<List<Tv>> = callbackFlow {
    val nsd = context.getSystemService(Context.NSD_SERVICE) as NsdManager
    val found = Channel<NsdServiceInfo>(Channel.UNLIMITED)
    val tvs = sortedMapOf<String, Tv>()

    fun change(update: () -> Unit) {
        val snapshot = synchronized(tvs) {
            update()
            tvs.values.toList()
        }
        trySend(snapshot)
    }

    val listener = object : NsdManager.DiscoveryListener {
        override fun onServiceFound(service: NsdServiceInfo) {
            found.trySend(service)
        }

        override fun onServiceLost(service: NsdServiceInfo) = change { tvs.remove(service.serviceName) }

        override fun onStartDiscoveryFailed(type: String, error: Int) {
            close(TvException("Couldn't look for TVs"))
        }

        override fun onDiscoveryStarted(type: String) = Unit
        override fun onDiscoveryStopped(type: String) = Unit
        override fun onStopDiscoveryFailed(type: String, error: Int) = Unit
    }

    // One at a time: Android refuses a resolve while another is running.
    launch {
        for (service in found) {
            val address = nsd.resolve(service) ?: continue
            change { tvs[service.serviceName] = Tv(service.serviceName, address) }
        }
    }

    nsd.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, listener)
    awaitClose {
        try {
            nsd.stopServiceDiscovery(listener)
        } catch (_: IllegalArgumentException) {
            // It never started.
        }
    }
}

@Suppress("DEPRECATION")
private suspend fun NsdManager.resolve(service: NsdServiceInfo): InetAddress? =
    suspendCancellableCoroutine { continuation ->
        resolveService(service, object : NsdManager.ResolveListener {
            override fun onServiceResolved(resolved: NsdServiceInfo) = continuation.resume(resolved.bestAddress())
            override fun onResolveFailed(failed: NsdServiceInfo, error: Int) = continuation.resume(null)
        })
    }

@Suppress("DEPRECATION")
private fun NsdServiceInfo.bestAddress(): InetAddress? =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
        hostAddresses.firstOrNull { it is Inet4Address } ?: hostAddresses.firstOrNull()
    } else {
        host
    }
