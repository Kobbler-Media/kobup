package com.kobup.app.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TvSetupScreen(onDone: () -> Unit, onEnterPin: () -> Unit, setup: TvSetupViewModel = viewModel()) {
    val serverUrl by setup.serverUrl.collectAsStateWithLifecycle()
    // Collected on every step: a TV's debugging ports only show up once they are turned on.
    val tvs by setup.tvs.collectAsStateWithLifecycle()
    val tv = setup.tv(tvs)
    val goBack = { if (!setup.back()) onDone() }
    BackHandler(onBack = goBack)

    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    val picking = setup.step == TvSetupStep.PICK || setup.step == TvSetupStep.ADDRESS
                    Text(tv?.name?.takeUnless { picking } ?: "Set up a TV")
                },
                navigationIcon = {
                    IconButton(onClick = goBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back")
                    }
                },
            )
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .imePadding()
                .verticalScroll(rememberScrollState())
                .padding(24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            if (setup.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            setup.progress?.let { Text(it, style = MaterialTheme.typography.titleMedium) }
            setup.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }

            val ready = !setup.busy
            when (setup.step) {
                TvSetupStep.PICK -> PickStep(tvs, ready, setup::pick, setup::enterAddress)
                TvSetupStep.ADDRESS -> AddressStep(serverUrl, ready, setup::useAddress)
                TvSetupStep.METHOD -> if (tv != null) MethodStep(tv, ready, setup::choose)
                TvSetupStep.REMOTE_CODE -> RemoteCodeStep(ready, setup::enterRemoteCode)
                TvSetupStep.GET_DOWNLOADER -> GetDownloaderStep(ready, setup::sendKobup, setup::openStoreAgain)
                TvSetupStep.GET_KOBUP -> GetKobupStep(ready, setup::connectTv, setup::sendKobup)
                TvSetupStep.NETWORK_ADB -> NetworkAdbStep(tv?.networkAdbPort != null, ready, setup::installOverNetworkAdb)
                TvSetupStep.WIRELESS_ADB -> if (tv != null) WirelessAdbStep(tv, ready, setup::installOverWirelessAdb)
                TvSetupStep.CONNECT -> ConnectStep(ready, onDone, setup::connectTv, onEnterPin)
            }
        }
    }
}
