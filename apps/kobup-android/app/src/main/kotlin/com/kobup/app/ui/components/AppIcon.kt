package com.kobup.app.ui.components

import android.graphics.Matrix
import android.graphics.Path
import android.graphics.drawable.AdaptiveIconDrawable
import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.GenericShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.asComposePath
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import coil3.compose.AsyncImage
import com.kobup.app.data.model.CatalogItem

/** The shape this device's launcher cuts icons to. */
private val launcherIconShape: Shape by lazy {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return@lazy CircleShape
    // Without bounds, an icon reports the device's mask on a 100 x 100 canvas.
    val mask = AdaptiveIconDrawable(null, null).iconMask
    GenericShape { size, _ ->
        val scaled = Path(mask).apply { transform(Matrix().apply { setScale(size.width / 100f, size.height / 100f) }) }
        addPath(scaled.asComposePath())
    }
}

@Composable
fun AppIcon(item: CatalogItem, size: Dp) = AppIcon(item.name, item.packageName, item.iconUrl, size)

/** The server's icon, else the installed app's own, else the app's initial. */
@Composable
fun AppIcon(name: String, packageName: String, iconUrl: String?, size: Dp) {
    val context = LocalContext.current
    val installedIcon = remember(packageName) {
        runCatching { context.packageManager.getApplicationIcon(packageName) }.getOrNull()
    }
    var urlFailed by remember(iconUrl) { mutableStateOf(false) }
    val model = iconUrl.takeUnless { urlFailed } ?: installedIcon
    val modifier = Modifier.size(size).clip(launcherIconShape)

    if (model != null) {
        AsyncImage(
            model = model,
            contentDescription = null,
            modifier = modifier,
            onError = { urlFailed = true },
        )
    } else {
        Box(
            modifier = modifier.background(MaterialTheme.colorScheme.secondaryContainer),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = name.take(1).uppercase(),
                color = MaterialTheme.colorScheme.onSecondaryContainer,
                fontSize = with(LocalDensity.current) { (size * 0.42f).toSp() },
                fontWeight = FontWeight.Bold,
            )
        }
    }
}
