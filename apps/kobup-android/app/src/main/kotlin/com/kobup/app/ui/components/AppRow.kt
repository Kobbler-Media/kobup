package com.kobup.app.ui.components

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.kobup.app.data.hasUpdate
import com.kobup.app.data.model.CatalogItem
import com.kobup.app.data.model.InstalledVersion
import com.kobup.app.data.repository.AppRepository
import com.kobup.app.ui.screens.AppInstaller
import com.kobup.app.ui.screens.InstallState
import com.kobup.app.ui.screens.RowAction
import com.kobup.app.ui.screens.rememberAppInstaller
import com.kobup.app.ui.screens.rowAction

private val PillShape = RoundedCornerShape(50)
private val TvButtonWidth = 136.dp

/**
 * One app, to install or remove in place.
 *
 * The buttons sit beside the part that opens the app's page rather than inside it: a remote
 * can't reach a focusable nested in the one it is on.
 */
@Composable
fun AppRow(
    item: CatalogItem,
    installed: InstalledVersion?,
    isTv: Boolean,
    focusRequester: FocusRequester,
    onDetails: () -> Unit,
) {
    val context = LocalContext.current
    val installer = rememberAppInstaller(item.packageName)
    val isSelf = item.packageName == context.packageName
    val launchIntent = remember(item.packageName, installed) {
        if (installed != null && !isSelf) AppRepository(context).getLaunchIntent(item.packageName) else null
    }
    val action = rowAction(
        state = installer.state,
        isInstalled = installed != null,
        hasUpdate = hasUpdate(installed, item.latestVersion),
        hasDownload = item.latestVersion != null,
        canOpen = launchIntent != null,
        isSelf = isSelf,
    )

    fun act(action: RowAction) = when (action) {
        RowAction.INSTALL, RowAction.UPDATE, RowAction.REINSTALL -> installer.installLatest(item)
        RowAction.OPEN -> context.startActivity(launchIntent)
        RowAction.RETRY -> installer.retry()
        RowAction.CANCEL -> installer.cancel()
    }

    Card(Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier.padding(end = if (isTv) 16.dp else 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(if (isTv) 12.dp else 4.dp),
        ) {
            Row(
                modifier = Modifier
                    .weight(1f)
                    .then(if (action == null) Modifier.focusRequester(focusRequester) else Modifier)
                    .then(if (isTv) Modifier.tvFocusable() else Modifier)
                    .clickable(onClick = onDetails)
                    .padding(if (isTv) 16.dp else 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                AppIcon(item, if (isTv) 56.dp else 48.dp)
                Spacer(Modifier.width(if (isTv) 16.dp else 12.dp))
                Column {
                    Text(
                        text = item.name,
                        style = if (isTv) MaterialTheme.typography.titleLarge else MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (item.description.isNotBlank()) {
                        Text(
                            text = item.description,
                            style = if (isTv) MaterialTheme.typography.bodyMedium else MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Progress(installer, item, installed)
                }
            }

            val canUninstall = installed != null && !isSelf && !installer.busy
            // Uninstalling takes this button away, and a remote's focus would go with it.
            val uninstall = {
                if (action != null) focusRequester.requestFocusSafely()
                installer.uninstall()
            }
            if (canUninstall && isTv) {
                OutlinedButton(
                    onClick = uninstall,
                    contentPadding = PaddingValues(horizontal = 14.dp),
                    modifier = Modifier.rowButton(isTv = true),
                ) { Text("Uninstall", maxLines = 1) }
            } else if (canUninstall) {
                IconButton(onClick = uninstall) {
                    Icon(Icons.Outlined.Delete, contentDescription = "Uninstall ${item.name}")
                }
            }

            // Always at the end of the row, so that a remote moves straight down the main buttons.
            if (action != null) {
                Button(
                    onClick = { act(action) },
                    contentPadding = PaddingValues(horizontal = 14.dp),
                    colors = if (action == RowAction.INSTALL || action == RowAction.UPDATE) {
                        ButtonDefaults.buttonColors()
                    } else {
                        ButtonDefaults.filledTonalButtonColors()
                    },
                    modifier = Modifier.focusRequester(focusRequester).rowButton(isTv),
                ) { Text(action.label, maxLines = 1) }
            }
        }
    }
}

@Composable
private fun Modifier.rowButton(isTv: Boolean): Modifier = if (isTv) {
    width(TvButtonWidth)
        .height(48.dp)
        .tvFocusable(focusedBorderColor = MaterialTheme.colorScheme.onSurface, shape = PillShape)
} else {
    this
}

@Composable
private fun Progress(installer: AppInstaller, item: CatalogItem, installed: InstalledVersion?) {
    val latest = item.latestVersion
    val isUpdate = hasUpdate(installed, latest)
    val text = when (installer.state) {
        InstallState.IDLE -> when {
            isUpdate -> "${installed?.name} → ${latest?.versionName}"
            installed != null -> "${installed.name} installed"
            latest != null -> latest.versionName
            else -> "No download available"
        }
        InstallState.FETCHING -> "Preparing..."
        InstallState.DOWNLOADING -> "Downloading ${(installer.progress * 100).toInt()}%"
        InstallState.WAITING -> "Waiting its turn..."
        InstallState.INSTALLING -> "Installing..."
        InstallState.UNINSTALLING -> "Uninstalling..."
        InstallState.ERROR -> installer.errorMessage
    }
    Text(
        text = text,
        style = MaterialTheme.typography.labelMedium,
        color = when {
            installer.state == InstallState.ERROR -> MaterialTheme.colorScheme.error
            installer.busy || isUpdate -> MaterialTheme.colorScheme.primary
            else -> MaterialTheme.colorScheme.onSurfaceVariant
        },
        maxLines = if (installer.state == InstallState.ERROR) 3 else 1,
        overflow = TextOverflow.Ellipsis,
    )
    if (installer.state == InstallState.DOWNLOADING) {
        LinearProgressIndicator(
            progress = { installer.progress },
            modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
        )
    }
}
