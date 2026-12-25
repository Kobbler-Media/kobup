@file:OptIn(ExperimentalSerializationApi::class)

package com.kobup.app.service.tv

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.decodeFromByteArray
import kotlinx.serialization.encodeToByteArray
import kotlinx.serialization.protobuf.ProtoBuf
import java.io.Closeable
import java.io.DataInputStream
import java.io.EOFException
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.security.cert.X509Certificate
import javax.net.ssl.SSLSocket

private const val CONNECT_TIMEOUT_MS = 5_000
private const val READ_TIMEOUT_MS = 10_000
private const val MAX_MESSAGE_BYTES = 1 shl 20

/** Length-prefixed protobuf messages over TLS. */
class TvSocket(address: InetAddress, port: Int, identity: TvIdentity) : Closeable {

    val socket: SSLSocket

    init {
        val plain = Socket()
        try {
            plain.connect(InetSocketAddress(address, port), CONNECT_TIMEOUT_MS)
            plain.soTimeout = READ_TIMEOUT_MS
            socket = identity.sslContext().socketFactory
                .createSocket(plain, address.hostAddress, port, true) as SSLSocket
        } catch (e: Exception) {
            plain.close()
            throw e
        }
    }

    private val input by lazy { DataInputStream(socket.inputStream.buffered()) }

    val tvCertificate: X509Certificate
        get() = socket.session.peerCertificates.first() as X509Certificate

    inline fun <reified T> send(message: T) = write(ProtoBuf.encodeToByteArray(message))

    inline fun <reified T> receive(): T = ProtoBuf.decodeFromByteArray(read())

    fun write(message: ByteArray) {
        var length = message.size
        val frame = ArrayList<Byte>(message.size + 5)
        while (length > 0x7f) {
            frame += (length and 0x7f or 0x80).toByte()
            length = length ushr 7
        }
        frame += length.toByte()
        socket.outputStream.write(frame.toByteArray() + message)
        socket.outputStream.flush()
    }

    fun read(): ByteArray {
        var length = 0
        var shift = 0
        while (true) {
            val byte = input.read()
            if (byte < 0) throw EOFException("The TV closed the connection")
            length = length or (byte and 0x7f shl shift)
            if (byte and 0x80 == 0) break
            shift += 7
            if (shift > 28) throw TvException("The TV sent something unexpected")
        }
        if (length !in 0..MAX_MESSAGE_BYTES) throw TvException("The TV sent something unexpected")
        return ByteArray(length).also(input::readFully)
    }

    override fun close() = socket.close()
}

open class TvException(message: String) : Exception(message)
