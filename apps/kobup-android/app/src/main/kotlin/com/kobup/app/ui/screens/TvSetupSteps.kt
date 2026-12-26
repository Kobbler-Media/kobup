package com.kobup.app.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Badge
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.kobup.app.service.tv.Tv
import com.kobup.app.service.tv.TvPairing
import com.kobup.app.service.tv.kobupShortAddress
import com.kobup.app.ui.components.CodeEntry

private val WIRELESS_CODE = Regex("[0-9]{6}")

private val DEVELOPER_OPTIONS = listOf(
    "Google TV: Settings → System → About, then press OK on “Android TV OS build” 7 times.",
    "Fire TV: Settings → My Fire TV → About, then press OK on the device's name 7 times.",
)

@Composable
fun PickStep(tvs: List<Tv>, enabled: Boolean, onPick: (Tv) -> Unit, onAddress: () -> Unit) {
    Body("Puts Kobup on a TV on this network and signs it in. Turn the TV on and pick it here.")
    if (tvs.isEmpty()) {
        LinearProgressIndicator(Modifier.fillMaxWidth())
        Text("Looking for TVs…")
    }
    for (tv in tvs) {
        Card(onClick = { onPick(tv) }, enabled = enabled, modifier = Modifier.fillMaxWidth()) {
            Text(tv.name, Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
        }
    }
    TextButton(onClick = onAddress, enabled = enabled, modifier = Modifier.fillMaxWidth()) {
        Text("Fire TV, or not listed?")
    }
}

@Composable
fun AddressStep(serverUrl: String?, enabled: Boolean, onAddress: (String) -> Unit) {
    Title("Enter the TV's address")
    Body(
        "Its IP address is in the TV's network settings. On a Fire TV: Settings → My Fire TV → About → Network.",
    )
    CodeEntry("IP address", "Continue", enabled, KeyboardType.Decimal, { '.' in it }, onAddress)
    serverUrl?.let {
        Note("Or do it from the TV: install Downloader from its app store and enter ${kobupShortAddress(it)}")
    }
}

private class Choice(val method: TvMethod, val title: String, val text: String)

@Composable
fun MethodStep(tv: Tv, enabled: Boolean, onChoose: (TvMethod) -> Unit) {
    val downloader = Choice(
        TvMethod.DOWNLOADER,
        "With the Downloader app",
        "Nothing to turn on first. The TV gets a free app from the Play Store, which installs Kobup. " +
            "You press a few buttons on the TV's remote. Works on cable and Wi-Fi.",
    )
    val network = Choice(
        TvMethod.NETWORK_ADB,
        "With USB debugging",
        if (tv.networkAdbPort != null) {
            "This TV has it turned on already. The phone does the installing, and you only answer one " +
                "question on the TV. Works on cable and Wi-Fi."
        } else {
            "The phone does the installing, once you turn on a developer setting. Works on cable and Wi-Fi. " +
                "For Fire TV and Google TV Streamer; many other TVs don't allow it over the network."
        },
    )
    val wireless = Choice(
        TvMethod.WIRELESS_ADB,
        "With wireless debugging",
        "The phone does the installing, once you turn on a developer setting and enter a code. Needs Android 11 " +
            "or newer, and the TV on Wi-Fi rather than a cable.",
    )
    val choices = when {
        !tv.remote -> listOf(network)
        tv.networkAdbPort != null -> listOf(network, downloader, wireless)
        else -> listOf(downloader, network, wireless)
    }

    Title("How should Kobup get there?")
    choices.forEachIndexed { index, choice ->
        Card(onClick = { onChoose(choice.method) }, enabled = enabled, modifier = Modifier.fillMaxWidth()) {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(choice.title, style = MaterialTheme.typography.titleMedium)
                    if (index == 0 && choices.size > 1) {
                        Badge(
                            containerColor = MaterialTheme.colorScheme.primary,
                            contentColor = MaterialTheme.colorScheme.onPrimary,
                        ) { Text("Easiest") }
                    }
                }
                Text(choice.text, style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
}

@Composable
fun RemoteCodeStep(enabled: Boolean, onCode: (String) -> Unit) {
    Title("Enter the code")
    Body("The TV is showing a 6-character code. It lets this phone open pages on the TV.")
    CodeEntry("Code", "Pair", enabled, KeyboardType.Password, TvPairing::isCode, onCode)
}

@Composable
fun GetDownloaderStep(enabled: Boolean, onContinue: () -> Unit, onAgain: () -> Unit) {
    Title("Install Downloader")
    Steps(
        "The TV is showing Downloader in the Play Store. Press Install with the TV's remote.",
        "Wait until the TV offers to open it. Leave it there and continue here.",
    )
    Actions("Continue", onContinue, enabled, "Show it again" to onAgain)
}

@Composable
fun GetKobupStep(enabled: Boolean, onInstalled: () -> Unit, onAgain: () -> Unit) {
    Title("Install Kobup")
    Steps(
        "Downloader is getting Kobup. The first time, the TV asks to allow installs: choose Settings and turn on " +
            "Downloader.",
        "Choose Install.",
        "Once the TV says the app is installed, continue here.",
    )
    Note("If nothing to install shows up on the TV, send it again.")
    Actions("Kobup is installed", onInstalled, enabled, "Send it again" to onAgain)
}

@Composable
fun NetworkAdbStep(turnedOn: Boolean, enabled: Boolean, onInstall: () -> Unit) {
    if (turnedOn) {
        Title("Ready to install")
        Body("USB debugging is on. When the TV asks to allow it from this phone, choose Allow.")
    } else {
        Title("Turn on USB debugging")
        Steps(
            "On the TV, turn on developer options.\n" + DEVELOPER_OPTIONS.joinToString("\n"),
            "Go back to System (My Fire TV on a Fire TV), open Developer options and turn on USB debugging or " +
                "ADB debugging.",
            "Install from here. When the TV asks to allow debugging, choose Allow.",
        )
    }
    Actions("Install Kobup", onInstall, enabled)
    if (!turnedOn) Note("If the TV won't connect, it doesn't allow this over the network. Go back and pick another way.")
    AfterwardsNote()
}

@Composable
fun WirelessAdbStep(tv: Tv, enabled: Boolean, onInstall: (code: String) -> Unit) {
    val turnedOn = tv.wirelessAdbPorts.isNotEmpty()
    Title(if (turnedOn) "Pair with the TV" else "Turn on wireless debugging")
    if (turnedOn) {
        Steps(
            "On the TV, open Settings → System → Developer options → Wireless debugging.",
            "Choose “Pair device with pairing code” and leave it open.",
            "Enter the 6-digit code here.",
        )
    } else {
        Steps(
            "On the TV, turn on developer options: Settings → System → About, then press OK on “Android TV OS " +
                "build” 7 times.",
            "Go back to System, open Developer options → Wireless debugging and turn it on. The TV has to be on " +
                "Wi-Fi.",
            "Choose “Pair device with pairing code” and leave it open.",
            "Enter the 6-digit code here.",
        )
    }
    CodeEntry("Pairing code", "Pair and install", enabled, KeyboardType.NumberPassword, WIRELESS_CODE::matches, onInstall)
    if (turnedOn) {
        TextButton(onClick = { onInstall("") }, enabled = enabled, modifier = Modifier.fillMaxWidth()) {
            Text("I've paired this phone before")
        }
    }
    AfterwardsNote()
}

@Composable
fun ConnectStep(enabled: Boolean, onDone: () -> Unit, onAgain: () -> Unit, onEnterPin: () -> Unit) {
    Title("Press Connect on the TV")
    Body(
        "Kobup is opening on the TV and asks to connect to your server. Press Connect there and it is signed in. " +
            "If it then asks for permission to install apps, turn that on for Kobup.",
    )
    Actions("Done", onDone, enabled, "Open it again" to onAgain, "It shows a PIN instead" to onEnterPin)
}

@Composable
private fun AfterwardsNote() = Note("You can turn debugging off again once Kobup is on the TV. It isn't needed for updates.")

@Composable
private fun Title(text: String) = Text(text, style = MaterialTheme.typography.headlineSmall)

@Composable
private fun Body(text: String) = Text(text, style = MaterialTheme.typography.bodyLarge)

@Composable
private fun Note(text: String) = Text(
    text,
    style = MaterialTheme.typography.bodyMedium,
    color = MaterialTheme.colorScheme.onSurfaceVariant,
)

@Composable
private fun Steps(vararg steps: String) {
    steps.forEachIndexed { index, step ->
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Text("${index + 1}", style = MaterialTheme.typography.titleLarge, color = MaterialTheme.colorScheme.primary)
            Text(step, Modifier.weight(1f).padding(top = 3.dp), style = MaterialTheme.typography.bodyLarge)
        }
    }
}

@Composable
private fun Actions(
    label: String,
    onClick: () -> Unit,
    enabled: Boolean,
    vararg others: Pair<String, () -> Unit>,
) {
    Button(onClick = onClick, enabled = enabled, modifier = Modifier.fillMaxWidth()) { Text(label) }
    for ((other, action) in others) {
        TextButton(onClick = action, enabled = enabled, modifier = Modifier.fillMaxWidth()) { Text(other) }
    }
}
