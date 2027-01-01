package com.kobup.app.ui.components

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.kobup.app.data.model.CatalogItem
import com.kobup.app.ui.screens.AppInstaller
import com.kobup.app.ui.screens.InstallState

/** How an install is going. Shows nothing while there is none. */
@Composable
fun InstallStatus(installer: AppInstaller, isTv: Boolean, buttonModifier: Modifier = Modifier) {
    Column {
        Status(installer, isTv, buttonModifier)
        if (installer.busy) {
            Spacer(Modifier.height(12.dp))
            OutlinedButton(
                onClick = installer::cancel,
                modifier = buttonModifier.then(if (isTv) Modifier.tvFocusable() else Modifier),
            ) {
                Text("Cancel")
            }
        }
    }
}

@Composable
private fun Status(installer: AppInstaller, isTv: Boolean, buttonModifier: Modifier) {
    when (installer.state) {
        InstallState.IDLE -> {}

        InstallState.FETCHING -> Working("Getting this version ready on the server...")

        InstallState.DOWNLOADING -> Column {
            Text("Downloading...", style = MaterialTheme.typography.bodyMedium)
            Spacer(Modifier.height(8.dp))
            LinearProgressIndicator(progress = { installer.progress }, modifier = Modifier.fillMaxWidth())
            Spacer(Modifier.height(4.dp))
            Text("${(installer.progress * 100).toInt()}%", style = MaterialTheme.typography.labelSmall)
        }

        InstallState.WAITING -> Working("Waiting for another app to finish installing...")

        InstallState.INSTALLING -> Working("Installing — confirm in the system dialog if prompted...")

        InstallState.UNINSTALLING -> Working("Uninstalling — confirm in the system dialog...")

        InstallState.ERROR -> Column {
            Text("Error: ${installer.errorMessage}", color = MaterialTheme.colorScheme.error)
            Spacer(Modifier.height(12.dp))
            Button(
                onClick = installer::retry,
                modifier = buttonModifier.then(if (isTv) Modifier.tvFocusable() else Modifier),
            ) {
                Text("Retry")
            }
        }
    }
}

@Composable
private fun Working(text: String) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        CircularProgressIndicator(modifier = Modifier.size(24.dp))
        Spacer(Modifier.width(12.dp))
        Text(text, style = MaterialTheme.typography.bodyMedium)
    }
}

@Composable
fun DowngradeDialog(installer: AppInstaller, item: CatalogItem) {
    val version = installer.downgrade ?: return
    AlertDialog(
        onDismissRequest = installer::cancelDowngrade,
        title = { Text("Go back to ${version.versionName}?") },
        text = {
            Text(
                "Android only installs an older version after uninstalling the newer one, which erases " +
                    "${item.name}'s data on this device: sign-ins, settings and downloads. Automatic updates " +
                    "for it then stay off until you update it yourself.",
            )
        },
        confirmButton = {
            TextButton(onClick = { installer.confirmDowngrade(item) }) { Text("Uninstall and go back") }
        },
        dismissButton = {
            TextButton(onClick = installer::cancelDowngrade) { Text("Cancel") }
        },
    )
}
