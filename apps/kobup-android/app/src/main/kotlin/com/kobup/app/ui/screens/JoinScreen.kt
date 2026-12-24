package com.kobup.app.ui.screens

import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.kobup.app.data.JoinMode
import com.kobup.app.data.ShareLinkRef
import com.kobup.app.data.model.CatalogItem
import com.kobup.app.data.model.SharedApp
import com.kobup.app.data.repository.AppRepository
import com.kobup.app.ui.components.AppIcon
import com.kobup.app.ui.components.requestFocusSafely
import com.kobup.app.ui.components.tvFocusable
import kotlinx.coroutines.launch
import retrofit2.HttpException

/** Any web page can open a kobup:// link, so nothing is joined until someone agrees to it here. */
@Composable
fun JoinScreen(
    link: ShareLinkRef,
    isTv: Boolean,
    onJoined: (CatalogItem) -> Unit,
    onCancel: () -> Unit,
) {
    val context = LocalContext.current
    val repo = remember { AppRepository(context) }
    val scope = rememberCoroutineScope()

    var app by remember { mutableStateOf<SharedApp?>(null) }
    var mode by remember { mutableStateOf(JoinMode.NEW_GUEST) }
    var error by remember { mutableStateOf<String?>(null) }
    var joining by remember { mutableStateOf(false) }
    val focusRequester = remember { FocusRequester() }

    LaunchedEffect(link) {
        try {
            val opened = repo.openShareLink(link)
            mode = repo.joinModeFor(opened)
            app = opened
        } catch (e: Exception) {
            error = shareLinkError(e)
        }
    }
    LaunchedEffect(app) {
        if (isTv && app != null) focusRequester.requestFocusSafely()
    }

    fun join(shared: SharedApp) {
        scope.launch {
            joining = true
            error = null
            try {
                val item = repo.join(shared, link.token, Build.MODEL, isTv)
                if (item != null) onJoined(item) else error = "${shared.name} isn't in this device's catalog."
            } catch (e: Exception) {
                error = shareLinkError(e)
            }
            joining = false
        }
    }

    Surface(modifier = Modifier.fillMaxSize()) {
        Column(
            modifier = Modifier.verticalScroll(rememberScrollState()).padding(32.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
        ) {
            val shared = app
            if (shared != null) {
                AppIcon(shared.name, shared.packageName, shared.iconUrl, 88.dp)
                Text(shared.name, style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.Bold)
                Text(
                    text = joinMessage(shared, mode),
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.widthIn(max = 480.dp),
                )
            }
            error?.let {
                Text(
                    text = it,
                    color = MaterialTheme.colorScheme.error,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.widthIn(max = 480.dp),
                )
            }
            val action = Modifier
                .heightIn(min = if (isTv) 56.dp else 48.dp)
                .focusRequester(focusRequester)
                .then(if (isTv) Modifier.tvFocusable() else Modifier)
            when {
                joining || (shared == null && error == null) -> CircularProgressIndicator()
                shared == null -> {}
                shared.updates && mode != JoinMode.OTHER_SERVER -> Button(onClick = { join(shared) }, modifier = action) {
                    Text(if (mode == JoinMode.ALREADY_PAIRED) "Show ${shared.name}" else "Get ${shared.name}")
                }
                !isTv -> Button(
                    onClick = { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(link.toString()))) },
                    modifier = action,
                ) {
                    Text("Download in browser")
                }
            }
            if (!joining) {
                TextButton(onClick = onCancel, modifier = if (isTv) Modifier.tvFocusable() else Modifier) {
                    Text("Not now")
                }
            }
        }
    }
}

private fun joinMessage(app: SharedApp, mode: JoinMode): String {
    val host = Uri.parse(app.serverUrl).host ?: app.serverUrl
    return when {
        !app.updates -> "This link is for version ${app.release?.versionName} only, so Kobup can't keep it up to date."
        mode == JoinMode.OTHER_SERVER ->
            "This app comes from $host, but Kobup is connected to a different server and can only follow one. " +
                "You can still download it in your browser."
        mode == JoinMode.ALREADY_PAIRED -> "This device is already connected to $host."
        else -> "Kobup will install ${app.name} from $host and keep it up to date. Only continue if you trust whoever sent the link."
    }
}

private fun shareLinkError(e: Exception): String =
    if (e is HttpException && e.code() == 404) {
        "This link has expired or been removed. Ask whoever sent it for a new one."
    } else {
        "Could not open the link: ${e.message ?: "unknown error"}"
    }
