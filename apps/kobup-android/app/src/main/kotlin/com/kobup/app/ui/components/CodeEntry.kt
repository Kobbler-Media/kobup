package com.kobup.app.ui.components

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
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
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType

/** A field for something read off another screen, and the button that sends it. */
@Composable
fun CodeEntry(
    label: String,
    action: String,
    enabled: Boolean,
    keyboard: KeyboardType,
    isComplete: (String) -> Boolean,
    onCode: (String) -> Unit,
) {
    var code by rememberSaveable { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    val canSubmit = enabled && isComplete(code)
    LaunchedEffect(Unit) { focus.requestFocusSafely() }

    OutlinedTextField(
        value = code,
        onValueChange = { code = it.trim().uppercase() },
        label = { Text(label) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(
            capitalization = KeyboardCapitalization.Characters,
            autoCorrectEnabled = false,
            keyboardType = keyboard,
            imeAction = ImeAction.Done,
        ),
        keyboardActions = KeyboardActions(onDone = { if (canSubmit) onCode(code) }),
        modifier = Modifier.fillMaxWidth().focusRequester(focus),
    )
    Button(onClick = { onCode(code) }, enabled = canSubmit, modifier = Modifier.fillMaxWidth()) { Text(action) }
}
