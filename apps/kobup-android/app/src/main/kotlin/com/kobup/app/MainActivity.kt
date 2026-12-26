package com.kobup.app

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import com.kobup.app.data.PairLink
import com.kobup.app.data.ShareLinkRef
import com.kobup.app.data.local.PrefsManager
import com.kobup.app.data.model.CatalogItem
import com.kobup.app.data.repository.AppRepository
import com.kobup.app.ui.screens.AppDetailScreen
import com.kobup.app.ui.screens.ApproveDeviceScreen
import com.kobup.app.ui.screens.CatalogScreen
import com.kobup.app.ui.screens.JoinScreen
import com.kobup.app.ui.screens.SettingsScreen
import com.kobup.app.ui.screens.SetupScreen
import com.kobup.app.ui.screens.ShareScreen
import com.kobup.app.ui.screens.TvSetupScreen
import com.kobup.app.ui.screens.VersionsScreen
import com.kobup.app.ui.theme.KobupTheme
import kotlinx.coroutines.flow.first
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

// The Kobup SDK's OPEN_APP intent names the app whose page it wants, forwarded by OpenAppActivity.
private const val EXTRA_OPEN_PACKAGE = "package_name"

class MainActivity : ComponentActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (!packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK)) {
            enableEdgeToEdge()
        }
        setContent {
            KobupTheme {
                KobupNavHost(
                    openPackage = intent.getStringExtra(EXTRA_OPEN_PACKAGE),
                    shareLink = intent.dataString?.let(ShareLinkRef::parse),
                    pairLink = intent.dataString?.let(PairLink::parse),
                )
            }
        }
    }
}

@Composable
private fun KobupNavHost(openPackage: String?, shareLink: ShareLinkRef?, pairLink: PairLink?) {
    val context = LocalContext.current
    val prefs = remember { PrefsManager(context) }
    val isSetupDone by prefs.isSetupDone.collectAsState(initial = null)
    val isTv = remember {
        context.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK)
    }

    val navController = rememberNavController()
    val json = remember { Json { ignoreUnknownKeys = true } }

    // Wait for initial prefs load
    val setupDone = isSetupDone ?: return

    // Fixed for the session: a new start destination resets the back stack, which would cut off
    // whichever screen is still registering the device it just signed in.
    val startDest = rememberSaveable { if (setupDone) "catalog" else "setup" }

    val notificationPermission = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) {}
    LaunchedEffect(setupDone) {
        if (setupDone && !isTv && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            notificationPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    fun openDetail(item: CatalogItem) {
        navController.navigate("detail/${android.net.Uri.encode(json.encodeToString(item))}")
    }

    fun openShareLink(link: ShareLinkRef) {
        navController.navigate("join/${android.net.Uri.encode(link.toString())}")
    }

    var shareLinkHandled by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(shareLink) {
        if (shareLink == null || shareLinkHandled) return@LaunchedEffect
        shareLinkHandled = true
        openShareLink(shareLink)
    }

    var openPackageHandled by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(setupDone, openPackage) {
        if (!setupDone || openPackage == null || openPackageHandled) return@LaunchedEffect
        val item = AppRepository.catalog.first { it.isNotEmpty() }.find { it.packageName == openPackage }
        openPackageHandled = true
        if (item != null) openDetail(item)
    }

    NavHost(navController = navController, startDestination = startDest) {
        composable("setup") {
            SetupScreen(
                isTv = isTv,
                pairLink = pairLink,
                onSetupComplete = {
                    navController.navigate("catalog") {
                        popUpTo("setup") { inclusive = true }
                    }
                },
                onShareLink = ::openShareLink,
            )
        }

        composable("catalog") {
            CatalogScreen(
                isTv = isTv,
                onAppClick = ::openDetail,
                onSettingsClick = {
                    navController.navigate("settings")
                },
                onSignedOut = {
                    navController.navigate("setup") {
                        popUpTo(0) { inclusive = true }
                    }
                },
            )
        }

        composable("detail/{itemJson}") { backStackEntry ->
            val itemJson = backStackEntry.arguments?.getString("itemJson") ?: return@composable
            val decoded = android.net.Uri.decode(itemJson)
            val item = json.decodeFromString<CatalogItem>(decoded)
            AppDetailScreen(
                initialItem = item,
                onBack = { navController.popBackStack() },
                onVersions = { navController.navigate("versions/${android.net.Uri.encode(json.encodeToString(it))}") },
                onShare = { navController.navigate("share/${android.net.Uri.encode(json.encodeToString(it))}") },
            )
        }

        composable("versions/{itemJson}") { backStackEntry ->
            val itemJson = backStackEntry.arguments?.getString("itemJson") ?: return@composable
            VersionsScreen(
                item = json.decodeFromString<CatalogItem>(itemJson),
                isTv = isTv,
                onBack = { navController.popBackStack() },
            )
        }

        composable("share/{itemJson}") { backStackEntry ->
            val itemJson = backStackEntry.arguments?.getString("itemJson") ?: return@composable
            ShareScreen(
                item = json.decodeFromString<CatalogItem>(itemJson),
                isTv = isTv,
                onBack = { navController.popBackStack() },
            )
        }

        composable("join/{link}") { backStackEntry ->
            val link = backStackEntry.arguments?.getString("link")?.let(ShareLinkRef::parse) ?: return@composable
            JoinScreen(
                link = link,
                isTv = isTv,
                onJoined = { item ->
                    navController.navigate("catalog") { popUpTo(0) { inclusive = true } }
                    openDetail(item)
                },
                onCancel = { navController.popBackStack() },
            )
        }

        composable("tv") {
            TvSetupScreen(
                onDone = { navController.popBackStack() },
                onEnterPin = { navController.navigate("approve") },
            )
        }

        composable("approve") {
            ApproveDeviceScreen(onBack = { navController.popBackStack() })
        }

        composable("settings") {
            SettingsScreen(
                onBack = { navController.popBackStack() },
                onShareLink = ::openShareLink,
                onSetUpTv = { navController.navigate("tv") },
                onApproveDevice = { navController.navigate("approve") },
                onLogout = {
                    navController.navigate("setup") {
                        popUpTo(0) { inclusive = true }
                    }
                },
            )
        }
    }
}
