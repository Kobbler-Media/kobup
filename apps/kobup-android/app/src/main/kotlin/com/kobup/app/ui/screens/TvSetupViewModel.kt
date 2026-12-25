package com.kobup.app.ui.screens

import android.app.Application
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.kobup.app.data.local.PrefsManager
import com.kobup.app.service.tv.DOWNLOADER_STORE_LINK
import com.kobup.app.service.tv.NotPairedException
import com.kobup.app.service.tv.Tv
import com.kobup.app.service.tv.TvException
import com.kobup.app.service.tv.TvIdentity
import com.kobup.app.service.tv.TvPairing
import com.kobup.app.service.tv.TvRemote
import com.kobup.app.service.tv.discoverTvs
import com.kobup.app.service.tv.kobupDownloadLink
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.IOException

enum class TvSetupStep { PICK, CODE, DOWNLOADER, KOBUP, APPROVE }

class TvSetupViewModel(app: Application) : AndroidViewModel(app) {

    val serverUrl = PrefsManager(app).serverUrl.stateIn(viewModelScope, SharingStarted.Eagerly, null)

    val tvs = discoverTvs(app)
        .catch { error = it.message }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(), emptyList())

    var step by mutableStateOf(TvSetupStep.PICK)
        private set
    var tv by mutableStateOf<Tv?>(null)
        private set
    var busy by mutableStateOf(false)
        private set
    var error by mutableStateOf<String?>(null)
        private set

    private var pairing: TvPairing? = null

    fun pick(chosen: Tv) {
        tv = chosen
        attempt {
            try {
                open(DOWNLOADER_STORE_LINK)
                step = TvSetupStep.DOWNLOADER
            } catch (_: NotPairedException) {
                startPairing()
            }
        }
    }

    fun enterCode(code: String) = attempt {
        val current = pairing ?: return@attempt
        val accepted = try {
            withContext(Dispatchers.IO) { current.finish(code) }
        } catch (e: IOException) {
            Log.w("Kobup", "TV pairing ended", e)
            startPairing()
            throw TvException("That took too long. Enter the new code on the TV.")
        }
        if (!accepted) throw TvException("That isn't the code on the TV")
        endPairing()
        open(DOWNLOADER_STORE_LINK)
        step = TvSetupStep.DOWNLOADER
    }

    fun openStoreAgain() = attempt { open(DOWNLOADER_STORE_LINK) }

    fun installKobup() = attempt {
        open(kobupDownloadLink(checkNotNull(serverUrl.value)))
        step = TvSetupStep.KOBUP
    }

    fun kobupInstalled() {
        error = null
        step = TvSetupStep.APPROVE
    }

    /** False when there is nothing to go back to. */
    fun back(): Boolean {
        if (step == TvSetupStep.PICK) return false
        error = null
        step = when (step) {
            TvSetupStep.APPROVE -> TvSetupStep.KOBUP
            TvSetupStep.KOBUP -> TvSetupStep.DOWNLOADER
            else -> TvSetupStep.PICK
        }
        viewModelScope.launch { endPairing() }
        return true
    }

    override fun onCleared() {
        val current = pairing ?: return
        // Closing a TLS socket writes to the network, which the main thread may not.
        Thread(current::close).start()
    }

    private suspend fun startPairing() {
        endPairing()
        pairing = withContext(Dispatchers.IO) { TvPairing.start(checkNotNull(tv).address, TvIdentity.load()) }
        step = TvSetupStep.CODE
    }

    private suspend fun endPairing() {
        val current = pairing ?: return
        pairing = null
        withContext(Dispatchers.IO) { current.close() }
    }

    private suspend fun open(link: String) = withContext(Dispatchers.IO) {
        TvRemote.open(checkNotNull(tv).address, TvIdentity.load(), link)
    }

    private fun attempt(action: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = null
        viewModelScope.launch {
            try {
                action()
            } catch (e: TvException) {
                error = e.message
            } catch (e: IOException) {
                Log.w("Kobup", "TV connection failed", e)
                error = "Couldn't reach ${tv?.name}. Is it on, and on the same network as this phone?"
            } finally {
                busy = false
            }
        }
    }
}
