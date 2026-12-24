package com.kobup.app.ui.screens

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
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
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.kobup.app.data.model.CatalogItem
import com.kobup.app.data.model.CreateShareLinkRequest
import com.kobup.app.data.model.ShareLink
import com.kobup.app.data.repository.AppRepository
import com.kobup.app.ui.components.QrCode
import com.kobup.app.ui.components.tvFocusable
import kotlinx.coroutines.launch

private val EXPIRIES = listOf("Never" to null, "1 day" to 1, "7 days" to 7, "30 days" to 30)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ShareScreen(item: CatalogItem, isTv: Boolean, onBack: () -> Unit) {
    val context = LocalContext.current
    val repo = remember { AppRepository(context) }
    val scope = rememberCoroutineScope()

    var links by remember { mutableStateOf<List<ShareLink>>(emptyList()) }
    var createdUrl by rememberSaveable { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    fun attempt(action: suspend () -> Unit) {
        scope.launch {
            busy = true
            error = null
            try {
                action()
                links = repo.getShareLinks(item.id).orEmpty()
            } catch (e: Exception) {
                error = e.message ?: "Something went wrong"
            }
            busy = false
        }
    }

    LaunchedEffect(item.id) { attempt {} }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Share ${item.name}") },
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
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(if (isTv) 32.dp else 24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            error?.let { Text(it, color = MaterialTheme.colorScheme.error) }

            val url = createdUrl
            if (url != null) {
                CreatedLink(url, isTv, onShare = { shareText(context, url) }, onDone = { createdUrl = null })
            } else {
                NewLinkForm(item, isTv, enabled = !busy) { request ->
                    attempt {
                        val created = repo.createShareLink(item.id, request).url
                        createdUrl = created
                        if (!isTv) shareText(context, created)
                    }
                }
            }

            if (links.isNotEmpty()) {
                Text("Links", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                links.forEach { link ->
                    LinkCard(link, isTv, enabled = !busy) { attempt { repo.deleteShareLink(link.id) } }
                }
            }
        }
    }
}

private fun shareText(context: Context, url: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, url)
    context.startActivity(Intent.createChooser(send, null))
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun NewLinkForm(
    item: CatalogItem,
    isTv: Boolean,
    enabled: Boolean,
    onCreate: (CreateShareLinkRequest) -> Unit,
) {
    var name by rememberSaveable { mutableStateOf("") }
    var everyUpdate by rememberSaveable { mutableStateOf(true) }
    var expiresInDays by rememberSaveable { mutableStateOf<Int?>(null) }
    val latest = item.latestVersion
    val focusable = if (isTv) Modifier.tvFocusable() else Modifier

    OutlinedTextField(
        value = name,
        onValueChange = { name = it.take(64) },
        label = { Text("Who is it for?") },
        singleLine = true,
        modifier = Modifier.fillMaxWidth(),
    )

    Text("Gives access to", style = MaterialTheme.typography.labelLarge)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        FilterChip(everyUpdate, { everyUpdate = true }, { Text("Every update") }, focusable)
        if (latest != null) {
            FilterChip(!everyUpdate, { everyUpdate = false }, { Text("Only ${latest.versionName}") }, focusable)
        }
    }
    Text(
        text = if (everyUpdate) {
            "They can download it, or open the link in Kobup to stay up to date. No account needed."
        } else {
            "They can download this version. No account needed."
        },
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )

    Text("Expires after", style = MaterialTheme.typography.labelLarge)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        EXPIRIES.forEach { (label, days) ->
            FilterChip(expiresInDays == days, { expiresInDays = days }, { Text(label) }, focusable)
        }
    }

    Button(
        enabled = enabled && name.isNotBlank() && latest != null,
        onClick = {
            if (latest != null) {
                val versionCode = if (everyUpdate) null else latest.versionCode
                onCreate(CreateShareLinkRequest(name.trim(), latest.channel, versionCode, expiresInDays))
            }
        },
        modifier = Modifier.fillMaxWidth().heightIn(min = if (isTv) 56.dp else 48.dp).then(focusable),
    ) {
        Text("Create link")
    }
}

@Composable
private fun CreatedLink(url: String, isTv: Boolean, onShare: () -> Unit, onDone: () -> Unit) {
    val focusable = if (isTv) Modifier.tvFocusable() else Modifier
    Column(
        modifier = Modifier.fillMaxWidth(),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        QrCode(url, description = "Share link", size = 240.dp)
        Text(
            text = if (isTv) "Scan this now, it won't be shown again" else "Scan or send this now, it won't be shown again",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (!isTv) Button(onClick = onShare) { Text("Send link") }
            TextButton(onClick = onDone, modifier = focusable) { Text("Done") }
        }
    }
}

@Composable
private fun LinkCard(link: ShareLink, isTv: Boolean, enabled: Boolean, onRemove: () -> Unit) {
    Card(modifier = Modifier.fillMaxWidth()) {
        Row(modifier = Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(modifier = Modifier.weight(1f)) {
                Text(link.name, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.Bold)
                Text(
                    text = describe(link),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            TextButton(
                onClick = onRemove,
                enabled = enabled,
                modifier = if (isTv) Modifier.tvFocusable() else Modifier,
            ) {
                Text("Remove", color = MaterialTheme.colorScheme.error)
            }
        }
    }
}

private fun describe(link: ShareLink): String = listOfNotNull(
    link.versionName?.let { "Only $it" } ?: "Every ${link.channel} update",
    link.expiresAt?.let { "until ${it.take(10)}" },
    when (link.devices) {
        0L -> null
        1L -> "on 1 device"
        else -> "on ${link.devices} devices"
    },
).joinToString(" · ")
