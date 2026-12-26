package com.kobup.app.ui.screens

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
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.kobup.app.data.repository.AppRepository
import com.kobup.app.ui.components.CodeEntry
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import java.io.IOException

private val PIN = Regex("[A-Z0-9]{4,32}")

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ApproveDeviceScreen(onBack: () -> Unit) {
    val context = LocalContext.current
    val repo = remember { AppRepository(context) }
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var approved by remember { mutableStateOf(false) }

    fun approve(pin: String) {
        busy = true
        error = null
        scope.launch {
            try {
                repo.approveDevice(pin)
                approved = true
            } catch (e: CancellationException) {
                throw e
            } catch (_: IOException) {
                error = "Couldn't reach the Kobup server"
            } catch (e: Exception) {
                error = e.message
            } finally {
                busy = false
            }
        }
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text("Sign in a device") },
                navigationIcon = {
                    IconButton(onClick = onBack) {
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
            if (approved) {
                Text("It's signed in", style = MaterialTheme.typography.headlineSmall)
                Text("Kobup carries on by itself on the other device.", style = MaterialTheme.typography.bodyLarge)
                Button(onClick = onBack, modifier = Modifier.fillMaxWidth()) { Text("Done") }
            } else {
                Text(
                    "Enter the PIN Kobup shows on the TV or phone in front of you. It gets the same apps as this one.",
                    style = MaterialTheme.typography.bodyLarge,
                )
                error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                CodeEntry("PIN", "Sign it in", !busy, KeyboardType.Password, PIN::matches, ::approve)
            }
        }
    }
}
