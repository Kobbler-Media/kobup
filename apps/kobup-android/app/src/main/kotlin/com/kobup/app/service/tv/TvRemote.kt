package com.kobup.app.service.tv

import java.io.EOFException
import java.net.InetAddress
import java.net.SocketException
import java.net.SocketTimeoutException
import javax.net.ssl.SSLException

private const val FEATURE_PING = 1
private const val FEATURE_KEY = 2
private const val FEATURE_POWER = 32
private const val FEATURE_OPEN_LINK = 512
private const val FEATURES = FEATURE_PING or FEATURE_KEY or FEATURE_POWER or FEATURE_OPEN_LINK

// Hanging up straight after sending can lose the link.
private const val LINGER_MS = 1_500

class NotPairedException : TvException("This phone isn't paired with the TV")

object TvRemote {
    const val PORT = 6466

    /** Opens [link] in whichever app on the TV handles it. */
    fun open(address: InetAddress, identity: TvIdentity, link: String, port: Int = PORT) {
        TvSocket(address, port, identity).use { socket ->
            // An unknown certificate only shows as the TV hanging up, during or after the handshake.
            var message = try {
                socket.receive<RemoteMessage>()
            } catch (e: SocketTimeoutException) {
                throw e
            } catch (_: SSLException) {
                throw NotPairedException()
            } catch (_: SocketException) {
                throw NotPairedException()
            } catch (_: EOFException) {
                throw NotPairedException()
            }
            var features = FEATURES
            var active = false
            // TVs only announce their start with FEATURE_POWER; any ping once active will do.
            while (message.start == null) {
                message.configure?.let { features = features and it.features }
                answer(socket, message, features)
                if (active && message.pingRequest != null) break
                active = active || message.setActive != null
                message = socket.receive()
            }
            if (features and FEATURE_OPEN_LINK == 0) throw TvException("This TV can't open links from a phone")
            socket.send(RemoteMessage(openLink = RemoteOpenLink(link)))
            linger(socket, features)
        }
    }

    private fun linger(socket: TvSocket, features: Int) {
        val until = System.nanoTime() + LINGER_MS * 1_000_000L
        socket.socket.soTimeout = LINGER_MS
        try {
            while (System.nanoTime() < until) {
                val message = socket.receive<RemoteMessage>()
                if (message.error != null) throw TvException("The TV couldn't open that")
                answer(socket, message, features)
            }
        } catch (_: SocketTimeoutException) {
        }
    }

    private fun answer(socket: TvSocket, message: RemoteMessage, features: Int) {
        when {
            message.configure != null -> socket.send(
                RemoteMessage(
                    configure = RemoteConfigure(features, RemoteDevice(1, "1", "atvremote", "1.0.0")),
                ),
            )
            message.setActive != null -> socket.send(RemoteMessage(setActive = RemoteSetActive(features)))
            message.pingRequest != null -> socket.send(RemoteMessage(pingResponse = message.pingRequest))
        }
    }
}
