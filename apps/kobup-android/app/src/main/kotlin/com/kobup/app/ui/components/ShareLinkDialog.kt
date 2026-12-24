package com.kobup.app.ui.components

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import com.kobup.app.data.ShareLinkRef

@Composable
fun ShareLinkDialog(onLink: (ShareLinkRef) -> Unit, onDismiss: () -> Unit) {
    var input by remember { mutableStateOf("") }
    val link = ShareLinkRef.parse(input)

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Open a share link") },
        text = {
            OutlinedTextField(
                value = input,
                onValueChange = { input = it },
                label = { Text("Paste the link you were sent") },
                singleLine = true,
                isError = input.isNotBlank() && link == null,
                supportingText = if (input.isNotBlank() && link == null) {
                    { Text("That isn't a Kobup share link") }
                } else {
                    null
                },
            )
        },
        confirmButton = {
            TextButton(
                enabled = link != null,
                onClick = {
                    onDismiss()
                    link?.let(onLink)
                },
            ) {
                Text("Open")
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
    )
}
