package com.kobup.app.service.tv

import android.content.Context
import com.flyfishxu.kadb.Kadb
import com.flyfishxu.kadb.cert.KadbCert
import com.flyfishxu.kadb.cert.OkioFilePrivateKeyStore
import com.flyfishxu.kadb.exception.AdbPairAuthException
import com.kobup.app.MainActivity
import okio.Path.Companion.toOkioPath
import java.io.Closeable
import java.io.File
import java.io.IOException
import java.net.InetAddress
import javax.net.ssl.SSLException

private const val CONNECT_TIMEOUT_MS = 5_000

// Covers someone finding the remote to answer the TV's "Allow debugging?".
private const val ANSWER_TIMEOUT_MS = 90_000

/** An ADB connection to a TV, over which the phone can do the whole install. */
class TvAdb private constructor(private val adb: Kadb) : Closeable {

    /** [packageName] is Kobup's, which gets to install apps without being sent to the TV's settings. */
    fun install(apk: File, packageName: String) {
        try {
            adb.install(apk, "-r")
        } catch (e: IllegalStateException) {
            throw TvException("The TV refused the install: ${e.message?.substringAfter("Failure ")?.trim()}")
        }
        // Devices before Android 8 have no such permission.
        adb.shell("appops set $packageName REQUEST_INSTALL_PACKAGES allow")
    }

    fun openInKobup(link: String, packageName: String) {
        require('\'' !in link)
        val activity = "$packageName/${MainActivity::class.java.name}"
        val result = adb.shell("am start -n $activity -a android.intent.action.VIEW -d '$link'")
        if ("Error" in result.allOutput) throw TvException("The TV couldn't open Kobup")
    }

    override fun close() = adb.close()

    companion object {
        fun loadIdentity(context: Context) {
            KadbCert.configure(OkioFilePrivateKeyStore(File(context.filesDir, "tv_adb_key.pem").toOkioPath()))
        }

        /** Waits for the TV's owner to allow it the first time. [onOpened] gets it early, to cancel the wait. */
        fun connect(address: InetAddress, port: Int, onOpened: (TvAdb) -> Unit): TvAdb {
            val tv = TvAdb(Kadb.create(address.hostAddress!!, port, CONNECT_TIMEOUT_MS, ANSWER_TIMEOUT_MS))
            onOpened(tv)
            try {
                tv.adb.shell("true")
                return tv
            } catch (e: IOException) {
                tv.close()
                // The TV may only refuse a certificate after the handshake.
                if (e is AdbPairAuthException || e is SSLException) throw NotPairedException()
                throw e
            }
        }

        suspend fun pair(address: InetAddress, port: Int, code: String) =
            Kadb.pair(address.hostAddress!!, port, code, "Kobup")
    }
}
