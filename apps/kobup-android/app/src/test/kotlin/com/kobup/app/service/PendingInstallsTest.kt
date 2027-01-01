package com.kobup.app.service

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

class PendingInstallsTest {

    @Test
    fun eachSessionGetsItsOwnResult() = runBlocking {
        val first = PendingInstalls.expect(1)
        val second = PendingInstalls.expect(2)
        val replaced = PendingInstalls.expect(3)
        PendingInstalls.forget(3)

        PendingInstalls.finish(2, InstallResult(0, null))
        PendingInstalls.finish(1, InstallResult(4, "invalid"))
        PendingInstalls.finish(3, InstallResult(0, null))

        assertEquals(InstallResult(4, "invalid"), first.await())
        assertEquals(InstallResult(0, null), second.await())
        assertFalse(replaced.isCompleted)
    }
}
