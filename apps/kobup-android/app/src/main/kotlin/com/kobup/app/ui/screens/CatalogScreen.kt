package com.kobup.app.ui.screens

import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.focusRestorer
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.kobup.app.data.availableUpdates
import com.kobup.app.data.model.CatalogItem
import com.kobup.app.data.model.InstalledVersion
import com.kobup.app.data.local.PrefsManager
import com.kobup.app.data.repository.AppRepository
import com.kobup.app.data.repository.SignedOutException
import com.kobup.app.ui.components.AppRow
import com.kobup.app.ui.components.rememberInstalledPackagesVersion
import com.kobup.app.ui.components.requestFocusSafely
import com.kobup.app.ui.components.tvFocusable
import kotlinx.coroutines.launch

private const val INITIAL_FOCUS_FRAMES = 12

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun CatalogScreen(
    isTv: Boolean,
    onAppClick: (CatalogItem) -> Unit,
    onSettingsClick: () -> Unit,
    onSignedOut: () -> Unit,
) {
    val context = LocalContext.current
    val repo = remember { AppRepository(context) }
    val isGuest by remember { PrefsManager(context).isGuest }.collectAsState(initial = false)
    val scope = rememberCoroutineScope()

    val catalog by AppRepository.catalog.collectAsState()
    val installedPackagesVersion = rememberInstalledPackagesVersion()
    val installedVersions = remember(catalog, installedPackagesVersion) {
        catalog.associate { it.packageName to repo.getInstalled(it.packageName) }
    }
    // Updates come first, but a row stays put once its update is in: others may be next in line.
    val apps = remember(catalog) {
        val updates = availableUpdates(catalog, repo::getInstalled, repo::isHeld)
        catalog.sortedByDescending { it in updates }
    }
    var isLoading by remember { mutableStateOf(catalog.isEmpty()) }
    var isRefreshing by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var signedOut by remember { mutableStateOf(false) }

    fun refresh(showRefreshIndicator: Boolean = false) {
        scope.launch {
            val surfaceErrors = showRefreshIndicator || catalog.isEmpty()
            when {
                showRefreshIndicator -> isRefreshing = true
                catalog.isEmpty() -> isLoading = true
            }
            if (surfaceErrors) error = null
            try {
                repo.refreshCatalog()
                error = null
                signedOut = false
            } catch (_: SignedOutException) {
                signedOut = true
                error = if (isGuest) {
                    "Your access was removed. Ask whoever shared their app with you for a new link."
                } else {
                    "This device was signed out. Pair it again to keep getting updates."
                }
            } catch (e: Exception) {
                if (surfaceErrors) error = e.message ?: "Failed to load catalog"
            } finally {
                isLoading = false
                isRefreshing = false
            }
        }
    }

    LifecycleResumeEffect(Unit) {
        refresh()
        onPauseOrDispose {}
    }

    val initialFocusRequester = remember { FocusRequester() }
    val firstRowFocusRequester = remember { FocusRequester() }
    var listHasFocus by remember { mutableStateOf(false) }

    LaunchedEffect(isTv, isLoading, error, catalog.isEmpty()) {
        if (!isTv || isLoading) return@LaunchedEffect
        if (error != null) {
            initialFocusRequester.requestFocusSafely()
            return@LaunchedEffect
        }
        if (catalog.isEmpty()) return@LaunchedEffect
        repeat(INITIAL_FOCUS_FRAMES) {
            withFrameNanos {}
            if (listHasFocus) return@LaunchedEffect
            initialFocusRequester.requestFocusSafely()
        }
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Kobup") },
                actions = {
                    IconButton(
                        onClick = { refresh(showRefreshIndicator = true) },
                        modifier = if (isTv) Modifier.tvFocusable(shape = CircleShape) else Modifier,
                    ) {
                        Icon(Icons.Default.Refresh, contentDescription = "Refresh")
                    }
                    IconButton(
                        onClick = onSettingsClick,
                        modifier = if (isTv) Modifier.tvFocusable(shape = CircleShape) else Modifier,
                    ) {
                        Icon(Icons.Default.Settings, contentDescription = "Settings")
                    }
                },
            )
        },
    ) { padding ->
        Column(modifier = Modifier.padding(padding)) {
            if (isGuest && !isLoading && error == null && catalog.none { it.packageName != context.packageName }) {
                Text(
                    "Nothing is shared with you any more. Links can expire or be removed, so ask for a new one.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(16.dp),
                )
            }

            Box(modifier = Modifier.weight(1f)) {
            when {
                isLoading -> {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator()
                    }
                }
                error != null -> {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Column(horizontalAlignment = Alignment.CenterHorizontally) {
                            Text(
                                text = error ?: "",
                                textAlign = TextAlign.Center,
                                modifier = Modifier.padding(horizontal = 32.dp),
                                color = MaterialTheme.colorScheme.error,
                                style = if (isTv) MaterialTheme.typography.bodyLarge else MaterialTheme.typography.bodyMedium,
                            )
                            Spacer(Modifier.height(16.dp))
                            androidx.compose.material3.Button(
                                onClick = {
                                    if (signedOut) {
                                        scope.launch {
                                            PrefsManager(context).clear()
                                            onSignedOut()
                                        }
                                    } else {
                                        refresh()
                                    }
                                },
                                modifier = Modifier
                                    .focusRequester(initialFocusRequester)
                                    .then(if (isTv) Modifier.tvFocusable() else Modifier),
                            ) {
                                Text(if (signedOut) "Set up again" else "Retry")
                            }
                        }
                    }
                }
                catalog.isEmpty() -> {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        Text(
                            "No apps available yet",
                            style = if (isTv) MaterialTheme.typography.headlineSmall else MaterialTheme.typography.bodyLarge,
                        )
                    }
                }
                isTv -> {
                    CatalogList(
                        apps = apps,
                        installedVersions = installedVersions,
                        isTv = true,
                        onAppClick = onAppClick,
                        firstRowFocusRequester = firstRowFocusRequester,
                        modifier = Modifier
                            .onFocusChanged { listHasFocus = it.hasFocus }
                            .focusRequester(initialFocusRequester)
                            .focusRestorer(firstRowFocusRequester)
                            .focusGroup(),
                    )
                }
                else -> {
                    PullToRefreshBox(
                        isRefreshing = isRefreshing,
                        onRefresh = { refresh(showRefreshIndicator = true) },
                        modifier = Modifier.fillMaxSize(),
                    ) {
                        CatalogList(
                            apps = apps,
                            installedVersions = installedVersions,
                            isTv = false,
                            onAppClick = onAppClick,
                            firstRowFocusRequester = firstRowFocusRequester,
                        )
                    }
                }
            }

            if (isTv && isRefreshing) {
                CircularProgressIndicator(
                    modifier = Modifier
                        .align(Alignment.TopCenter)
                        .padding(top = 16.dp),
                )
            }
            }
        }
    }
}

@Composable
private fun CatalogList(
    apps: List<CatalogItem>,
    installedVersions: Map<String, InstalledVersion?>,
    isTv: Boolean,
    onAppClick: (CatalogItem) -> Unit,
    firstRowFocusRequester: FocusRequester,
    modifier: Modifier = Modifier,
) {
    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = if (isTv) PaddingValues(horizontal = 32.dp, vertical = 16.dp) else PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        itemsIndexed(apps, key = { _, item -> item.id }) { index, item ->
            AppRow(
                item = item,
                installed = installedVersions[item.packageName],
                isTv = isTv,
                focusRequester = if (index == 0) firstRowFocusRequester else remember { FocusRequester() },
                onDetails = { onAppClick(item) },
            )
        }
    }
}
