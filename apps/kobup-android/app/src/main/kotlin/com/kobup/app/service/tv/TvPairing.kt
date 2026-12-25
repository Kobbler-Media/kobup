package com.kobup.app.service.tv

import java.io.Closeable
import java.math.BigInteger
import java.net.InetAddress
import java.security.MessageDigest
import java.security.cert.X509Certificate
import java.security.interfaces.RSAPublicKey

private const val CODE_LENGTH = 6
private val CODE = Regex("[0-9a-fA-F]{$CODE_LENGTH}")
private const val ROLE_INPUT = 1

/** Pairing under way: the TV is showing a code. */
class TvPairing private constructor(private val socket: TvSocket, private val identity: TvIdentity) : Closeable {

    /** False if that isn't the code on the TV, which can then be tried again. */
    fun finish(code: String): Boolean {
        val bytes = parseCode(code) ?: return false
        val secret = pairingSecret(identity.certificate, socket.tvCertificate, bytes.drop(1).toByteArray())
        if (secret[0] != bytes[0]) return false
        socket.exchange(message(secret = PairingSecret(secret))).secretAck ?: throw unexpected()
        return true
    }

    override fun close() = socket.close()

    companion object {
        const val PORT = 6467

        fun start(address: InetAddress, identity: TvIdentity, port: Int = PORT): TvPairing {
            val socket = TvSocket(address, port, identity)
            try {
                val encoding = CodeEncoding(CodeEncoding.HEXADECIMAL, CODE_LENGTH)
                socket.exchange(message(request = PairingRequest("atvremote", "Kobup")))
                    .requestAck ?: throw unexpected()
                socket.exchange(message(options = PairingOptions(listOf(encoding), ROLE_INPUT)))
                    .options ?: throw unexpected()
                socket.exchange(message(configuration = PairingConfiguration(encoding, ROLE_INPUT)))
                    .configurationAck ?: throw unexpected()
                return TvPairing(socket, identity)
            } catch (e: Exception) {
                socket.close()
                throw e
            }
        }

        fun isCode(text: String): Boolean = parseCode(text) != null

        private fun parseCode(text: String): ByteArray? =
            text.takeIf(CODE::matches)?.chunked(2)?.map { it.toInt(16).toByte() }?.toByteArray()

        private fun TvSocket.exchange(message: PairingMessage): PairingMessage {
            send(message)
            val reply = receive<PairingMessage>()
            if (reply.status != PairingMessage.STATUS_OK) throw TvException("The TV refused to pair")
            return reply
        }

        private fun message(
            request: PairingRequest? = null,
            options: PairingOptions? = null,
            configuration: PairingConfiguration? = null,
            secret: PairingSecret? = null,
        ) = PairingMessage(
            PairingMessage.VERSION,
            PairingMessage.STATUS_OK,
            request = request,
            options = options,
            configuration = configuration,
            secret = secret,
        )

        private fun unexpected() = TvException("The TV sent something unexpected")
    }
}

/** What both ends derive from their certificates and the code; its first byte starts the code. */
fun pairingSecret(phone: X509Certificate, tv: X509Certificate, nonce: ByteArray): ByteArray =
    MessageDigest.getInstance("SHA-256").run {
        for (certificate in listOf(phone, tv)) {
            val key = certificate.publicKey as RSAPublicKey
            update(key.modulus.unsignedBytes())
            update(key.publicExponent.unsignedBytes())
        }
        digest(nonce)
    }

private fun BigInteger.unsignedBytes(): ByteArray =
    toByteArray().let { if (it.size > 1 && it[0] == 0.toByte()) it.copyOfRange(1, it.size) else it }
