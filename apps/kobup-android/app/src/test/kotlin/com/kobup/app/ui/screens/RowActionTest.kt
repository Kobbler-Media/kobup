package com.kobup.app.ui.screens

import org.junit.Assert.assertEquals
import org.junit.Test

class RowActionTest {

    @Test
    fun mainButtonFollowsTheApp() {
        data class Case(
            val expected: RowAction?,
            val state: InstallState = InstallState.IDLE,
            val isInstalled: Boolean = true,
            val hasUpdate: Boolean = false,
            val hasDownload: Boolean = true,
            val canOpen: Boolean = true,
            val isSelf: Boolean = false,
        )
        val busy = InstallState.entries - InstallState.IDLE - InstallState.ERROR
        val cases = listOf(
            Case(RowAction.INSTALL, isInstalled = false, canOpen = false),
            Case(null, isInstalled = false, canOpen = false, hasDownload = false),
            Case(RowAction.UPDATE, hasUpdate = true),
            Case(RowAction.UPDATE, hasUpdate = true, isSelf = true),
            Case(RowAction.OPEN),
            Case(RowAction.OPEN, hasDownload = false),
            Case(RowAction.REINSTALL, canOpen = false),
            Case(null, canOpen = false, hasDownload = false),
            Case(null, isSelf = true),
            Case(RowAction.RETRY, state = InstallState.ERROR, hasUpdate = true),
        ) + busy.map { Case(RowAction.CANCEL, state = it, hasUpdate = true) }
        cases.forEach { c ->
            val action = rowAction(c.state, c.isInstalled, c.hasUpdate, c.hasDownload, c.canOpen, c.isSelf)
            assertEquals(c.toString(), c.expected, action)
        }
    }
}
