package com.kobup.app.service.tv

import java.io.Closeable
import java.io.File
import java.net.InetAddress
import java.net.Socket
import java.nio.file.Files
import java.security.KeyStore
import java.security.PrivateKey
import java.security.cert.X509Certificate
import java.util.concurrent.CopyOnWriteArrayList
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLServerSocket
import javax.net.ssl.SSLSocket
import javax.net.ssl.X509TrustManager
import kotlin.concurrent.thread
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.decodeFromByteArray
import kotlinx.serialization.encodeToByteArray
import kotlinx.serialization.protobuf.ProtoBuf

class TestCertificate private constructor(private val store: KeyStore) {
    val certificate get() = store.getCertificate("k") as X509Certificate
    val identity get() = TvIdentity(store.getKey("k", PASSWORD) as PrivateKey, certificate)

    fun serverContext(accept: (X509Certificate) -> Boolean): SSLContext {
        val keys = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm())
            .apply { init(store, PASSWORD) }
        val clients = object : X509TrustManager {
            override fun checkClientTrusted(chain: Array<X509Certificate>, type: String) {
                if (!accept(chain[0])) throw java.security.cert.CertificateException("unknown phone")
            }

            override fun checkServerTrusted(chain: Array<X509Certificate>, type: String) = Unit
            override fun getAcceptedIssuers() = emptyArray<X509Certificate>()
        }
        return SSLContext.getInstance("TLS").apply { init(keys.keyManagers, arrayOf(clients), null) }
    }

    companion object {
        private val PASSWORD = "password".toCharArray()

        fun create(name: String): TestCertificate {
            val file = File(Files.createTempDirectory("kobup-tv").toFile(), "k.p12")
            val exit = ProcessBuilder(
                File(System.getProperty("java.home"), "bin/keytool").path,
                "-genkeypair", "-alias", "k", "-keyalg", "RSA", "-keysize", "2048", "-dname", "CN=$name",
                "-storetype", "PKCS12", "-storepass", String(PASSWORD), "-keystore", file.path,
            ).redirectErrorStream(true).start().waitFor()
            check(exit == 0) { "keytool failed" }
            val store = KeyStore.getInstance("PKCS12").apply { file.inputStream().use { load(it, PASSWORD) } }
            file.parentFile!!.deleteRecursively()
            return TestCertificate(store)
        }
    }
}

private const val POWER = 32

/** A TV's pairing and remote services, over real TLS on local ports. */
@OptIn(ExperimentalSerializationApi::class)
class FakeTv(private val own: TestCertificate) : Closeable {
    val address: InetAddress = InetAddress.getLoopbackAddress()
    val openedLinks = CopyOnWriteArrayList<String>()
    var features = ALL_FEATURES
    var refusePairing = false

    private val paired = CopyOnWriteArrayList<X509Certificate>()
    private val nonce = byteArrayOf(0x0a, 0xf3.toByte())
    private val pairing = listen({ true }, ::pair)
    private val remote = listen({ it in paired }, ::control)

    val pairingPort get() = pairing.localPort
    val remotePort get() = remote.localPort

    fun trust(certificate: X509Certificate) {
        paired += certificate
    }

    fun codeFor(phone: X509Certificate): String =
        (pairingSecret(phone, own.certificate, nonce).take(1) + nonce.toList())
            .joinToString("") { "%02X".format(it) }

    private fun listen(accept: (X509Certificate) -> Boolean, serve: (SSLSocket) -> Unit): SSLServerSocket {
        val server = own.serverContext(accept).serverSocketFactory
            .createServerSocket(0, 5, address) as SSLServerSocket
        server.needClientAuth = true
        thread(isDaemon = true) {
            while (!server.isClosed) {
                val client = runCatching { server.accept() as SSLSocket }.getOrNull() ?: break
                thread(isDaemon = true) {
                    client.use {
                        try {
                            serve(it)
                        } catch (_: Exception) {
                            // The phone sees the connection close.
                        }
                    }
                }
            }
        }
        return server
    }

    private fun pair(socket: SSLSocket) {
        fun reply(message: PairingMessage) = socket.sendFrame(ProtoBuf.encodeToByteArray(message))
        fun next() = ProtoBuf.decodeFromByteArray<PairingMessage>(socket.readFrame())

        check(next().request!!.clientName == "Kobup")
        if (refusePairing) return reply(PairingMessage(2, 400))
        reply(PairingMessage(2, 200, requestAck = Empty()))
        reply(PairingMessage(2, 200, options = next().options))
        next().configuration!!
        reply(PairingMessage(2, 200, configurationAck = Empty()))
        val phone = socket.session.peerCertificates[0] as X509Certificate
        check(next().secret!!.secret.contentEquals(pairingSecret(phone, own.certificate, nonce)))
        paired += phone
        reply(PairingMessage(2, 200, secretAck = Empty()))
    }

    private fun control(socket: SSLSocket) {
        fun reply(message: RemoteMessage) = socket.sendFrame(ProtoBuf.encodeToByteArray(message))
        fun next() = ProtoBuf.decodeFromByteArray<RemoteMessage>(socket.readFrame())

        reply(RemoteMessage(configure = RemoteConfigure(features)))
        val agreed = next().configure!!.features
        check(agreed and features == agreed)
        reply(RemoteMessage(setActive = RemoteSetActive()))
        check(next().setActive!!.features == agreed)
        // Real TVs only announce the start to a remote that follows their power state.
        if (agreed and POWER != 0) reply(RemoteMessage(start = Empty()))
        reply(RemoteMessage(pingRequest = RemotePing(7)))
        val replies = listOf(next(), next())
        check(replies.any { it.pingResponse?.id == 7 })
        openedLinks += replies.firstNotNullOf { it.openLink }.link
        socket.getInputStream().read()
    }

    override fun close() {
        pairing.close()
        remote.close()
    }

    companion object {
        const val ALL_FEATURES = 639
    }
}

private fun Socket.sendFrame(message: ByteArray) {
    check(message.size < 0x80)
    getOutputStream().write(byteArrayOf(message.size.toByte()) + message)
}

private fun Socket.readFrame(): ByteArray {
    val input = getInputStream()
    var length = input.read()
    if (length and 0x80 != 0) length = (length and 0x7f) or (input.read() shl 7)
    return input.readNBytes(length)
}
