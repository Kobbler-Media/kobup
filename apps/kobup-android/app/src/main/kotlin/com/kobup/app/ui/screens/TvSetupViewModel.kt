package com.kobup.app.ui.screens

import android.app.Application
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.kobup.app.data.PairLink
import com.kobup.app.data.local.PrefsManager
import com.kobup.app.data.repository.AppRepository
import com.kobup.app.service.PinService
import com.kobup.app.service.tv.DOWNLOADER_STORE_LINK
import com.kobup.app.service.tv.NotPairedException
import com.kobup.app.service.tv.Tv
import com.kobup.app.service.tv.TvAdb
import com.kobup.app.service.tv.TvException
import com.kobup.app.service.tv.TvIdentity
import com.kobup.app.service.tv.TvPairing
import com.kobup.app.service.tv.TvRemote
import com.kobup.app.service.tv.discoverTvs
import com.kobup.app.service.tv.kobupDownloadLink
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.Closeable
import java.io.File
import java.io.IOException
import java.net.ConnectException
import java.net.InetAddress
import kotlin.coroutines.coroutineContext

enum class TvMethod { DOWNLOADER, NETWORK_ADB, WIRELESS_ADB }

enum class TvSetupStep {
    PICK,
    ADDRESS,
    METHOD,

    // Through Downloader
    REMOTE_CODE,
    GET_DOWNLOADER,
    GET_KOBUP,

    // Over ADB
    NETWORK_ADB,
    WIRELESS_ADB,

    CONNECT,
}

class TvSetupViewModel(app: Application) : AndroidViewModel(app) {

    private val prefs = PrefsManager(app)
    private val repo = AppRepository(app)

    val serverUrl = prefs.serverUrl.stateIn(viewModelScope, SharingStarted.Eagerly, null)

    val tvs = discoverTvs(app)
        .catch { error = it.message }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    var step by mutableStateOf(TvSetupStep.PICK)
        private set
    var busy by mutableStateOf(false)
        private set
    var progress by mutableStateOf<String?>(null)
        private set
    var error by mutableStateOf<String?>(null)
        private set

    private var picked by mutableStateOf<Tv?>(null)
    private var method = TvMethod.DOWNLOADER
    private var work: Job? = null

    /** What is connected to the TV and has to be closed to abandon it. */
    private var connection: Closeable? = null

    /** The TV being set up, with what it offers right now. */
    fun tv(current: List<Tv>): Tv? = picked?.let { tv -> current.find { it.address == tv.address } ?: tv }

    fun pick(tv: Tv) {
        picked = tv
        go(TvSetupStep.METHOD)
    }

    fun enterAddress() = go(TvSetupStep.ADDRESS)

    fun useAddress(text: String) = attempt {
        val address = withContext(Dispatchers.IO) {
            try {
                InetAddress.getByName(text.trim())
            } catch (_: IOException) {
                throw TvException("That isn't an address on this network")
            }
        }
        picked = Tv("TV at ${address.hostAddress}", address)
        step = TvSetupStep.METHOD
    }

    fun choose(chosen: TvMethod) {
        method = chosen
        when (chosen) {
            TvMethod.DOWNLOADER -> attempt {
                try {
                    openLink(DOWNLOADER_STORE_LINK)
                    step = TvSetupStep.GET_DOWNLOADER
                } catch (_: NotPairedException) {
                    startPairing()
                }
            }
            TvMethod.NETWORK_ADB -> go(TvSetupStep.NETWORK_ADB)
            TvMethod.WIRELESS_ADB -> go(TvSetupStep.WIRELESS_ADB)
        }
    }

    fun enterRemoteCode(code: String) = attempt {
        val pairing = connection as? TvPairing ?: return@attempt
        val accepted = try {
            withContext(Dispatchers.IO) { pairing.finish(code) }
        } catch (e: IOException) {
            Log.w("Kobup", "TV pairing ended", e)
            startPairing()
            throw TvException("That took too long. Enter the new code on the TV.")
        }
        if (!accepted) throw TvException("That isn't the code on the TV")
        disconnect()
        openLink(DOWNLOADER_STORE_LINK)
        step = TvSetupStep.GET_DOWNLOADER
    }

    fun openStoreAgain() = attempt { openLink(DOWNLOADER_STORE_LINK) }

    fun sendKobup() = attempt {
        openLink(kobupDownloadLink(checkNotNull(serverUrl.value)))
        step = TvSetupStep.GET_KOBUP
    }

    fun installOverNetworkAdb() = attempt {
        val tv = currentTv()
        installOverAdb(tv, listOf(tv.networkAdbPort ?: Tv.DEFAULT_ADB_PORT))
    }

    /** With a blank [code], for a TV this phone was paired with before. */
    fun installOverWirelessAdb(code: String) = attempt {
        if (code.isNotBlank()) {
            val tv = currentTv()
            val port = tv.pairingPort
                ?: throw TvException("The TV isn't showing a pairing code. Open “Pair device with pairing code” on it.")
            progress = "Pairing…"
            loadAdbIdentity()
            try {
                TvAdb.pair(tv.address, port, code)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.w("Kobup", "ADB pairing failed", e)
                throw TvException("The TV didn't accept that code. If it has closed the code, open a new one.")
            }
        }
        val tv = currentTv()
        if (tv.wirelessAdbPorts.isEmpty()) throw TvException("Turn on Wireless debugging on the TV first")
        try {
            installOverAdb(tv, tv.wirelessAdbPorts)
        } catch (_: NotPairedException) {
            throw TvException("The TV doesn't know this phone yet. Enter the pairing code it shows.")
        }
    }

    /** Opens Kobup on the TV, already approved. */
    fun connectTv() = attempt {
        if (method == TvMethod.DOWNLOADER) {
            openLink(approvedSignIn())
        } else {
            val tv = currentTv()
            val ports = if (method == TvMethod.NETWORK_ADB) {
                listOf(tv.networkAdbPort ?: Tv.DEFAULT_ADB_PORT)
            } else {
                tv.wirelessAdbPorts
            }
            connectAdb(tv, ports) { it.openInKobup(approvedSignIn(), packageName) }
        }
        step = TvSetupStep.CONNECT
    }

    /** False when there is nothing to go back to. */
    fun back(): Boolean {
        val previous = when (step) {
            TvSetupStep.PICK -> return false
            TvSetupStep.ADDRESS -> TvSetupStep.PICK
            TvSetupStep.METHOD -> TvSetupStep.PICK
            TvSetupStep.GET_KOBUP -> TvSetupStep.GET_DOWNLOADER
            else -> TvSetupStep.METHOD
        }
        work?.cancel()
        closeInBackground()
        go(previous)
        return true
    }

    override fun onCleared() = closeInBackground()

    private val packageName get() = getApplication<Application>().packageName

    private fun go(next: TvSetupStep) {
        error = null
        step = next
    }

    private fun currentTv() = checkNotNull(tv(tvs.value))

    private suspend fun startPairing() {
        disconnect()
        connection = onTv { TvPairing.start(it.address, TvIdentity.load()) }
        step = TvSetupStep.REMOTE_CODE
    }

    private suspend fun openLink(link: String) = onTv { TvRemote.open(it.address, TvIdentity.load(), link) }

    private suspend fun installOverAdb(tv: Tv, ports: List<Int>) {
        val apk = File(getApplication<Application>().cacheDir, "kobup-tv.apk")
        try {
            connectAdb(tv, ports) { adb ->
                progress = "Downloading Kobup…"
                repo.downloadKobup(apk)
                progress = "Installing Kobup on the TV…"
                adb.install(apk, packageName)
                progress = "Signing the TV in…"
                adb.openInKobup(approvedSignIn(), packageName)
            }
        } finally {
            apk.delete()
        }
        step = TvSetupStep.CONNECT
    }

    private suspend fun connectAdb(tv: Tv, ports: List<Int>, use: suspend (TvAdb) -> Unit) {
        progress = "Connecting. If the TV asks to allow debugging, choose Allow."
        loadAdbIdentity()
        withContext(Dispatchers.IO) {
            val adb = ports.firstNotNullOfOrNull { port ->
                try {
                    TvAdb.connect(tv.address, port) { connection = it }
                } catch (_: ConnectException) {
                    null
                } catch (e: IOException) {
                    coroutineContext.ensureActive()
                    Log.w("Kobup", "ADB connection failed", e)
                    throw TvException("The TV didn't let this phone in. Allow debugging when it asks, then try again.")
                }
            } ?: throw TvException("${tv.name} isn't accepting debugging connections. Check that it is turned on there.")
            adb.use { use(it) }
        }
    }

    private suspend fun loadAdbIdentity() = withContext(Dispatchers.IO) { TvAdb.loadIdentity(getApplication()) }

    private suspend fun approvedSignIn(): String {
        val pin = withContext(Dispatchers.IO) { PinService().createPin() }
        repo.approveDevice(pin)
        return PairLink(checkNotNull(serverUrl.value), pin).toString()
    }

    private suspend fun <T> onTv(action: (Tv) -> T): T {
        val tv = currentTv()
        return withContext(Dispatchers.IO) {
            try {
                action(tv)
            } catch (e: IOException) {
                Log.w("Kobup", "TV connection failed", e)
                throw TvException("Couldn't reach ${tv.name}. Is it on, and on the same network as this phone?")
            }
        }
    }

    private suspend fun disconnect() {
        val current = connection ?: return
        connection = null
        withContext(Dispatchers.IO) { current.close() }
    }

    // Closing a TLS socket writes to the network, which the main thread may not.
    private fun closeInBackground() {
        val current = connection ?: return
        connection = null
        Thread(current::close).start()
    }

    private fun attempt(action: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = null
        work = viewModelScope.launch {
            try {
                action()
            } catch (e: CancellationException) {
                throw e
            } catch (e: IOException) {
                Log.w("Kobup", "TV setup failed", e)
                error = "Couldn't reach the Kobup server"
            } catch (e: Exception) {
                Log.w("Kobup", "TV setup failed", e)
                error = e.message ?: "Something went wrong"
            } finally {
                busy = false
                progress = null
            }
        }
    }
}
