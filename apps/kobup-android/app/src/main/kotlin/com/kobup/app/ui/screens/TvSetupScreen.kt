package com.kobup.app.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.kobup.app.service.tv.Tv
import com.kobup.app.service.tv.TvPairing
import com.kobup.app.service.tv.kobupShortAddress
import com.kobup.app.ui.components.requestFocusSafely

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TvSetupScreen(onDone: () -> Unit, setup: TvSetupViewModel = viewModel()) {
    val serverUrl by setup.serverUrl.collectAsStateWithLifecycle()
    val goBack = { if (!setup.back()) onDone() }
    BackHandler(onBack = goBack)

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(setup.tv?.name?.takeIf { setup.step != TvSetupStep.PICK } ?: "Set up a TV") },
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
            setup.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }

            when (setup.step) {
                TvSetupStep.PICK -> {
                    val tvs by setup.tvs.collectAsStateWithLifecycle()
                    PickStep(tvs, serverUrl, enabled = !setup.busy, onPick = setup::pick)
                }
                TvSetupStep.CODE -> CodeStep(enabled = !setup.busy, onCode = setup::enterCode)
                TvSetupStep.DOWNLOADER -> ActionStep(
                    title = "Install Downloader",
                    text = "The TV is showing Downloader in the Play Store. Install it with the TV's remote " +
                        "and continue once the TV offers to open it.",
                    action = "Continue",
                    onAction = setup::installKobup,
                    secondary = "Show it again",
                    onSecondary = setup::openStoreAgain,
                    enabled = !setup.busy,
                )
                TvSetupStep.KOBUP -> ActionStep(
                    title = "Install Kobup",
                    text = "Downloader is getting Kobup. The first time, the TV asks to allow installs: choose " +
                        "Settings and turn on Downloader. Then choose Install, and Open.\n\n" +
                        "If nothing to install shows up on the TV, send it again.",
                    action = "Kobup is open",
                    onAction = setup::kobupInstalled,
                    secondary = "Send it again",
                    onSecondary = setup::installKobup,
                    enabled = !setup.busy,
                )
                TvSetupStep.APPROVE -> {
                    val uriHandler = LocalUriHandler.current
                    ActionStep(
                        title = "Sign the TV in",
                        text = "Kobup on the TV is showing a PIN. Enter it on the next page to connect the TV " +
                            "to your account.",
                        action = "Enter the PIN",
                        onAction = { serverUrl?.let { uriHandler.openUri("${it.trimEnd('/')}/pin-login?type=device") } },
                        secondary = "Done",
                        onSecondary = onDone,
                        enabled = true,
                    )
                }
            }
        }
    }
}

@Composable
private fun PickStep(tvs: List<Tv>, serverUrl: String?, enabled: Boolean, onPick: (Tv) -> Unit) {
    Text(
        "Puts Kobup on an Android or Google TV on this network, wired or Wi-Fi. Turn the TV on and pick it here.",
        style = MaterialTheme.typography.bodyLarge,
    )
    if (tvs.isEmpty()) {
        LinearProgressIndicator(Modifier.fillMaxWidth())
        Text("Looking for TVs…")
    }
    for (tv in tvs) {
        Card(
            onClick = { onPick(tv) },
            enabled = enabled,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text(tv.name, Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
        }
    }
    serverUrl?.let {
        Text(
            "Not listed, or a Fire TV? Install Downloader from its app store and enter ${kobupShortAddress(it)}",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun CodeStep(enabled: Boolean, onCode: (String) -> Unit) {
    var code by rememberSaveable { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    val submit = { if (enabled && TvPairing.isCode(code)) onCode(code) }
    LaunchedEffect(Unit) { focus.requestFocusSafely() }

    StepText("Enter the code", "The TV is showing a 6-character code. It lets this phone open pages on the TV.")
    OutlinedTextField(
        value = code,
        onValueChange = { code = it.trim().uppercase() },
        label = { Text("Code") },
        singleLine = true,
        keyboardOptions = KeyboardOptions(
            capitalization = KeyboardCapitalization.Characters,
            autoCorrectEnabled = false,
            keyboardType = KeyboardType.Password,
            imeAction = ImeAction.Done,
        ),
        keyboardActions = KeyboardActions(onDone = { submit() }),
        modifier = Modifier.fillMaxWidth().focusRequester(focus),
    )
    Button(onClick = submit, enabled = enabled && TvPairing.isCode(code), modifier = Modifier.fillMaxWidth()) {
        Text("Pair")
    }
}

@Composable
private fun ActionStep(
    title: String,
    text: String,
    action: String,
    onAction: () -> Unit,
    secondary: String,
    onSecondary: () -> Unit,
    enabled: Boolean,
) {
    StepText(title, text)
    Button(onClick = onAction, enabled = enabled, modifier = Modifier.fillMaxWidth()) { Text(action) }
    TextButton(onClick = onSecondary, enabled = enabled, modifier = Modifier.fillMaxWidth()) { Text(secondary) }
}

@Composable
private fun StepText(title: String, text: String) {
    Text(title, style = MaterialTheme.typography.headlineSmall)
    Text(text, style = MaterialTheme.typography.bodyLarge)
}
