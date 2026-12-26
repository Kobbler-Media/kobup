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

/** The Android TVs on this network and what they offer, as that changes. */
fun discoverTvs(context: Context): Flow<List<Tv>> = callbackFlow {
    val nsd = context.getSystemService(Context.NSD_SERVICE) as NsdManager
    val announced = Channel<Pair<TvService, NsdServiceInfo>>(Channel.UNLIMITED)
    val found = mutableMapOf<Pair<TvService, String>, FoundService>()

    fun change(update: () -> Unit) {
        val tvs = synchronized(found) {
            update()
            tvsAmong(found.values)
        }
        trySend(tvs)
    }

    // One at a time: Android refuses a resolve while another is running.
    launch {
        for ((service, info) in announced) {
            val resolved = nsd.resolve(info) ?: continue
            val address = resolved.bestAddress() ?: continue
            val name = info.serviceName
            change { found[service to name] = FoundService(service, name, address, resolved.port) }
        }
    }

    val listeners = TvService.entries.map { service ->
        object : NsdManager.DiscoveryListener {
            override fun onServiceFound(info: NsdServiceInfo) {
                announced.trySend(service to info)
            }

            override fun onServiceLost(info: NsdServiceInfo) = change { found.remove(service to info.serviceName) }

            override fun onStartDiscoveryFailed(type: String, error: Int) {
                if (service == TvService.REMOTE) close(TvException("Couldn't look for TVs"))
            }

            override fun onDiscoveryStarted(type: String) = Unit
            override fun onDiscoveryStopped(type: String) = Unit
            override fun onStopDiscoveryFailed(type: String, error: Int) = Unit
        }.also { nsd.discoverServices(service.type, NsdManager.PROTOCOL_DNS_SD, it) }
    }
    awaitClose {
        for (listener in listeners) {
            try {
                nsd.stopServiceDiscovery(listener)
            } catch (_: IllegalArgumentException) {
                // It never started.
            }
        }
    }
}

@Suppress("DEPRECATION")
private suspend fun NsdManager.resolve(info: NsdServiceInfo): NsdServiceInfo? =
    suspendCancellableCoroutine { continuation ->
        resolveService(info, object : NsdManager.ResolveListener {
            override fun onServiceResolved(resolved: NsdServiceInfo) = continuation.resume(resolved)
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
