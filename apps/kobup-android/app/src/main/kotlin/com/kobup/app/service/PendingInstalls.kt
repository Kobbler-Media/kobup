package com.kobup.app.service

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Deferred
import java.util.concurrent.ConcurrentHashMap

data class InstallResult(val status: Int, val message: String?)

/** Installer sessions whose outcome Android has yet to report. */
object PendingInstalls {
    private val sessions = ConcurrentHashMap<Int, CompletableDeferred<InstallResult>>()

    fun expect(sessionId: Int): Deferred<InstallResult> =
        CompletableDeferred<InstallResult>().also { sessions[sessionId] = it }

    fun finish(sessionId: Int, result: InstallResult) {
        sessions.remove(sessionId)?.complete(result)
    }

    fun forget(sessionId: Int) {
        sessions.remove(sessionId)
    }
}
