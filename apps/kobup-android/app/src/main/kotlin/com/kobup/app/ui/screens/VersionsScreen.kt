package com.kobup.app.ui.screens

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Badge
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.kobup.app.data.isSameAs
import com.kobup.app.data.model.AppVersion
import com.kobup.app.data.model.CatalogItem
import com.kobup.app.data.repository.AppRepository
import com.kobup.app.ui.components.DowngradeDialog
import com.kobup.app.ui.components.InstallStatus
import com.kobup.app.ui.components.ReleaseNotes
import com.kobup.app.ui.components.rememberInstalledPackagesVersion
import com.kobup.app.ui.components.tvFocusable
import java.text.DateFormat
import java.text.ParseException
import java.text.SimpleDateFormat
import java.util.Locale
import java.util.TimeZone

private const val COLLAPSED_LINES = 4

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VersionsScreen(item: CatalogItem, isTv: Boolean, onBack: () -> Unit) {
    val context = LocalContext.current
    val repo = remember { AppRepository(context) }
    val installer = rememberAppInstaller(item.packageName)
    val packagesVersion = rememberInstalledPackagesVersion()
    val installed = remember(packagesVersion) { repo.getInstalled(item.packageName) }

    var versions by remember { mutableStateOf<List<AppVersion>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var attempt by remember { mutableIntStateOf(0) }
    var installingId by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(attempt) {
        error = null
        try {
            versions = repo.getVersions(item.slug)
        } catch (e: Exception) {
            error = e.message ?: "Could not load the versions"
        }
    }

    DowngradeDialog(installer, item)

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("${item.name} versions") },
                navigationIcon = {
                    IconButton(
                        onClick = onBack,
                        modifier = if (isTv) Modifier.tvFocusable(shape = CircleShape) else Modifier,
                    ) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
                    }
                },
            )
        },
    ) { padding ->
        LazyColumn(
            modifier = Modifier.fillMaxSize().padding(padding),
            contentPadding = PaddingValues(if (isTv) 32.dp else 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            error?.let { message ->
                item {
                    Text(message, color = MaterialTheme.colorScheme.error)
                    OutlinedButton(
                        onClick = { attempt++ },
                        modifier = if (isTv) Modifier.tvFocusable() else Modifier,
                    ) { Text("Retry") }
                }
            }
            // Started from another screen, so there is no telling which version it is.
            if (installingId == null && installer.state != InstallState.IDLE) item { InstallStatus(installer, isTv) }
            val loaded = versions
            if (loaded == null && error == null) item { CircularProgressIndicator() }
            if (loaded?.isEmpty() == true) item { Text("No versions yet") }
            items(loaded.orEmpty(), key = { it.id }) { version ->
                VersionCard(
                    version = version,
                    isInstalled = installed != null && version.isSameAs(installed),
                    isLatest = version.versionCode != null && version.versionCode == item.latestVersion?.versionCode,
                    isTv = isTv,
                    canInstall = !installer.busy,
                    onInstall = {
                        installingId = version.id
                        installer.install(item) { repo.awaitVersion(item.slug, version.id) }
                    },
                ) {
                    if (version.id == installingId) InstallStatus(installer, isTv)
                }
            }
        }
    }
}

@Composable
private fun VersionCard(
    version: AppVersion,
    isInstalled: Boolean,
    isLatest: Boolean,
    isTv: Boolean,
    canInstall: Boolean,
    onInstall: () -> Unit,
    status: @Composable () -> Unit,
) {
    var expanded by rememberSaveable { mutableStateOf(false) }
    Card(Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .then(if (isTv) Modifier.tvFocusable() else Modifier)
                .clickable(enabled = !version.releaseNotes.isNullOrBlank()) { expanded = !expanded }
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    version.versionName,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                )
                if (isInstalled) Tag("Installed")
                if (isLatest) Tag("Latest")
                if (version.prerelease) Tag("Pre-release")
            }
            version.publishedAt?.let {
                Text(
                    formatDate(it),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            version.releaseNotes?.takeIf { it.isNotBlank() }?.let {
                ReleaseNotes(it, maxLines = if (expanded) Int.MAX_VALUE else COLLAPSED_LINES)
            }
        }
        Column(
            modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (!isInstalled) {
                OutlinedButton(
                    onClick = onInstall,
                    enabled = canInstall,
                    // Moving down with a remote skips anything narrower than the changelog above it.
                    modifier = if (isTv) Modifier.fillMaxWidth().tvFocusable() else Modifier,
                ) { Text("Install") }
            }
            status()
        }
    }
}

@Composable
private fun Tag(text: String) {
    Badge(
        containerColor = MaterialTheme.colorScheme.secondaryContainer,
        contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
    ) { Text(text) }
}

/** The API sends UTC timestamps without a zone. */
private fun formatDate(timestamp: String): String = try {
    val utc = SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.US).apply { timeZone = TimeZone.getTimeZone("UTC") }
    utc.parse(timestamp)?.let { DateFormat.getDateInstance(DateFormat.MEDIUM).format(it) } ?: timestamp
} catch (_: ParseException) {
    timestamp
}
