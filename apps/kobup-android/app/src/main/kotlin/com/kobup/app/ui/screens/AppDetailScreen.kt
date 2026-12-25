package com.kobup.app.ui.screens

import android.content.pm.PackageManager
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Launch
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.History
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Update
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.kobup.app.data.changes
import com.kobup.app.data.hasUpdate
import com.kobup.app.data.isSameAs
import com.kobup.app.data.model.AppVersion
import com.kobup.app.data.model.CatalogItem
import com.kobup.app.data.model.InstalledVersion
import com.kobup.app.data.model.LatestBySlugResponse
import com.kobup.app.data.repository.AppRepository
import com.kobup.app.ui.components.AppIcon
import com.kobup.app.ui.components.DowngradeDialog
import com.kobup.app.ui.components.InstallStatus
import com.kobup.app.ui.components.WhatsNew
import com.kobup.app.ui.components.rememberInstalledPackagesVersion
import com.kobup.app.ui.components.requestFocusSafely
import com.kobup.app.ui.components.tvFocusable
import kotlinx.coroutines.launch

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AppDetailScreen(
    initialItem: CatalogItem,
    onBack: () -> Unit,
    onShare: (CatalogItem) -> Unit,
    onVersions: (CatalogItem) -> Unit,
) {
    val context = LocalContext.current
    val isTv = remember {
        context.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK)
    }
    val repo = remember { AppRepository(context) }
    val scope = rememberCoroutineScope()

    val catalog by AppRepository.catalog.collectAsState()
    val item = catalog.find { it.slug == initialItem.slug } ?: initialItem
    val installedPackagesVersion = rememberInstalledPackagesVersion()
    val installed = remember(item.packageName, installedPackagesVersion) { repo.getInstalled(item.packageName) }
    val isHeld = remember(item.packageName, installedPackagesVersion) { repo.isHeld(item.packageName) }
    val isInstalled = installed != null
    val launchIntent = remember(item.packageName, isInstalled) {
        if (isInstalled) repo.getLaunchIntent(item.packageName) else null
    }
    val latestVersionName = item.latestVersion?.versionName
    val hasUpdate = hasUpdate(installed, item.latestVersion)
    val installer = rememberAppInstaller(item, repo)
    val installState = installer.state

    var artifactInfo by remember { mutableStateOf<LatestBySlugResponse?>(null) }
    var artifactLoading by remember { mutableStateOf(true) }
    var versions by remember { mutableStateOf<List<AppVersion>>(emptyList()) }

    LaunchedEffect(item.latestVersion?.versionCode) { installer.latestIs(item.latestVersion?.versionCode) }

    LifecycleResumeEffect(Unit) {
        scope.launch {
            try {
                repo.refreshCatalog()
            } catch (_: Exception) {
                // Keep showing what we have; the catalog screen surfaces load errors.
            }
        }
        onPauseOrDispose {}
    }

    LaunchedEffect(item.slug, item.latestVersion?.versionCode) {
        if (artifactInfo == null) artifactLoading = true
        try {
            artifactInfo = repo.getLatestBySlug(item.slug)
        } catch (_: Exception) {
            // No artifact available
        }
        artifactLoading = false
    }

    LaunchedEffect(item.slug, item.latestVersion?.versionCode) {
        try {
            versions = repo.getVersions(item.slug)
        } catch (_: Exception) {
            // The versions screen says what went wrong; here there is just no changelog.
        }
    }

    var canShare by remember { mutableStateOf(false) }
    LaunchedEffect(item.id) {
        canShare = try {
            repo.getShareLinks(item.id) != null
        } catch (_: Exception) {
            false
        }
    }

    val actionFocusRequester = remember { FocusRequester() }
    val hasActionButton = when (installState) {
        InstallState.IDLE -> !artifactLoading && artifactInfo != null
        InstallState.INSTALLED, InstallState.ERROR -> true
        else -> false
    }

    LaunchedEffect(isTv, artifactLoading, installState) {
        if (!isTv) return@LaunchedEffect
        if (!hasActionButton && launchIntent == null) return@LaunchedEffect
        actionFocusRequester.requestFocusSafely()
    }

    fun startInstall() {
        val info = artifactInfo ?: return
        installer.install(item) { info }
    }

    DowngradeDialog(installer, item)

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(item.name) },
                navigationIcon = {
                    IconButton(
                        onClick = onBack,
                        modifier = if (isTv) Modifier.tvFocusable(shape = CircleShape) else Modifier,
                    ) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
                    }
                },
                actions = {
                    if (canShare) {
                        IconButton(
                            onClick = { onShare(item) },
                            modifier = if (isTv) Modifier.tvFocusable(shape = CircleShape) else Modifier,
                        ) {
                            Icon(Icons.Default.Share, contentDescription = "Share")
                        }
                    }
                },
            )
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(if (isTv) 32.dp else 24.dp)
                .verticalScroll(rememberScrollState()),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                AppIcon(item, if (isTv) 80.dp else 64.dp)
                Spacer(Modifier.width(if (isTv) 24.dp else 16.dp))
                Column {
                    Text(
                        text = item.name,
                        style = if (isTv) MaterialTheme.typography.headlineMedium else MaterialTheme.typography.headlineSmall,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = item.packageName,
                        style = if (isTv) MaterialTheme.typography.bodyMedium else MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }

            Spacer(Modifier.height(if (isTv) 32.dp else 24.dp))

            Text(
                text = item.description,
                style = if (isTv) MaterialTheme.typography.bodyLarge else MaterialTheme.typography.bodyLarge,
            )

            Spacer(Modifier.height(if (isTv) 32.dp else 24.dp))

            // Version info
            Column(verticalArrangement = Arrangement.spacedBy(if (isTv) 12.dp else 8.dp)) {
                if (installed != null) {
                    DetailRow("Installed version", installed.name)
                }
                if (latestVersionName != null) {
                    DetailRow("Latest version", latestVersionName)
                }
                if (item.latestVersion?.channel != null) {
                    DetailRow("Channel", item.latestVersion.channel)
                }
                val sizeBytes = artifactInfo?.sizeBytes
                if (sizeBytes != null) {
                    DetailRow("Size", formatFileSize(sizeBytes))
                }
            }

            if (isHeld) {
                Spacer(Modifier.height(16.dp))
                Text(
                    "You went back to this version, so it isn't updated automatically. Updating it yourself " +
                        "turns automatic updates on again.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            Spacer(Modifier.height(32.dp))

            if (launchIntent != null) {
                OutlinedButton(
                    onClick = { context.startActivity(launchIntent) },
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = if (isTv) 56.dp else 48.dp)
                        .then(if (hasActionButton) Modifier else Modifier.focusRequester(actionFocusRequester))
                        .then(if (isTv) Modifier.tvFocusable() else Modifier),
                ) {
                    Icon(Icons.AutoMirrored.Filled.Launch, contentDescription = null)
                    Spacer(Modifier.width(8.dp))
                    Text("Open ${item.name}")
                }
                Spacer(Modifier.height(if (isTv) 16.dp else 12.dp))
            }

            // Install/Update button
            when (installState) {
                InstallState.IDLE -> {
                    if (artifactLoading) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            CircularProgressIndicator(modifier = Modifier.size(24.dp))
                            Spacer(Modifier.width(12.dp))
                            Text("Loading artifact info...")
                        }
                    } else if (artifactInfo != null) {
                        Button(
                            onClick = { startInstall() },
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(min = if (isTv) 56.dp else 48.dp)
                                .focusRequester(actionFocusRequester)
                                .then(if (isTv) Modifier.tvFocusable() else Modifier),
                        ) {
                            Icon(
                                imageVector = if (hasUpdate) Icons.Default.Update else Icons.Default.Download,
                                contentDescription = null,
                            )
                            Spacer(Modifier.width(8.dp))
                            Text(
                                text = when {
                                    hasUpdate -> "Update to $latestVersionName"
                                    isInstalled -> "Reinstall"
                                    else -> "Install"
                                },
                            )
                        }
                    } else {
                        Text(
                            text = "No download available",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }

                InstallState.INSTALLED -> {
                    InstallStatus(installer, isTv)
                    Spacer(Modifier.height(12.dp))
                    Button(
                        onClick = onBack,
                        modifier = Modifier
                            .focusRequester(actionFocusRequester)
                            .then(if (isTv) Modifier.tvFocusable() else Modifier),
                    ) {
                        Text("Back to catalog")
                    }
                }

                else -> InstallStatus(installer, isTv, Modifier.focusRequester(actionFocusRequester))
            }

            Changelog(item, installed, repo.getPreviousVersion(item.packageName), versions)

            if (versions.isNotEmpty()) {
                Spacer(Modifier.height(24.dp))
                OutlinedButton(
                    onClick = { onVersions(item) },
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = if (isTv) 56.dp else 48.dp)
                        .then(if (isTv) Modifier.tvFocusable() else Modifier),
                ) {
                    Icon(Icons.Default.History, contentDescription = null)
                    Spacer(Modifier.width(8.dp))
                    Text("All versions")
                }
            }
        }
    }
}

/** What updating would bring, or else what the last update brought. */
@Composable
private fun Changelog(
    item: CatalogItem,
    installed: InstalledVersion?,
    previous: InstalledVersion?,
    versions: List<AppVersion>,
) {
    val latest = item.latestVersion?.let { InstalledVersion(it.versionName, it.versionCode) } ?: return
    val (title, news) = when {
        installed == null -> "What's new in ${latest.name}" to versions.filter { it.isSameAs(latest) }
        latest.code > installed.code ->
            "New since ${installed.name}" to changes(versions, after = installed, upTo = latest)
        previous != null ->
            "New since you updated from ${previous.name}" to changes(versions, after = previous, upTo = installed)
        else -> "What's new in ${installed.name}" to versions.filter { it.isSameAs(installed) }
    }
    WhatsNew(title, news, Modifier.padding(top = 32.dp))
}

@Composable
private fun DetailRow(label: String, value: String) {
    Row {
        Text(
            text = "$label: ",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(
            text = value,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = FontWeight.Medium,
        )
    }
}

private fun formatFileSize(bytes: Long): String {
    return when {
        bytes >= 1_000_000_000 -> "%.1f GB".format(bytes / 1_000_000_000.0)
        bytes >= 1_000_000 -> "%.1f MB".format(bytes / 1_000_000.0)
        bytes >= 1_000 -> "%.1f KB".format(bytes / 1_000.0)
        else -> "$bytes B"
    }
}
