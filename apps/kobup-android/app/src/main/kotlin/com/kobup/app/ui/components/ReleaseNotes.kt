package com.kobup.app.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.kobup.app.data.model.AppVersion
import com.kobup.app.data.plainNotes

@Composable
fun ReleaseNotes(notes: String, modifier: Modifier = Modifier, maxLines: Int = Int.MAX_VALUE) {
    Text(
        text = remember(notes) { plainNotes(notes) },
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier,
    )
}

/** The notes of several versions under one heading; nothing if none of them has any. */
@Composable
fun WhatsNew(title: String, versions: List<AppVersion>, modifier: Modifier = Modifier) {
    val described = versions.filter { !it.releaseNotes.isNullOrBlank() }
    if (described.isEmpty()) return
    Column(modifier, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
        described.forEach { version ->
            Column {
                if (versions.size > 1) {
                    Text(version.versionName, style = MaterialTheme.typography.labelLarge)
                }
                ReleaseNotes(version.releaseNotes.orEmpty())
            }
        }
    }
}
