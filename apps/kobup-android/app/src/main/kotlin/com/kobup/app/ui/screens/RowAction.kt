package com.kobup.app.ui.screens

enum class RowAction(val label: String) {
    INSTALL("Install"),
    UPDATE("Update"),
    OPEN("Open"),
    REINSTALL("Reinstall"),
    RETRY("Retry"),
    CANCEL("Cancel"),
}

/** What the main button of an app's row does. Null leaves the row without one. */
fun rowAction(
    state: InstallState,
    isInstalled: Boolean,
    hasUpdate: Boolean,
    hasDownload: Boolean,
    canOpen: Boolean,
    isSelf: Boolean,
): RowAction? = when {
    state == InstallState.ERROR -> RowAction.RETRY
    state != InstallState.IDLE -> RowAction.CANCEL
    hasUpdate -> RowAction.UPDATE
    !isInstalled -> RowAction.INSTALL.takeIf { hasDownload }
    isSelf -> null
    canOpen -> RowAction.OPEN
    // Also gives a remote's focus somewhere to stay once an app that can't be opened is installed.
    else -> RowAction.REINSTALL.takeIf { hasDownload }
}
