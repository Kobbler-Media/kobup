package com.kobup.app.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel
import com.google.zxing.qrcode.encoder.Encoder
import kotlin.math.ceil

@Composable
fun QrCode(text: String, description: String, size: Dp) {
    val matrix = remember(text) { Encoder.encode(text, ErrorCorrectionLevel.M).matrix }
    Canvas(
        modifier = Modifier
            .size(size)
            .background(Color.White, RoundedCornerShape(12.dp))
            .padding(16.dp)
            .semantics { contentDescription = description },
    ) {
        val module = this.size.width / matrix.width
        // Whole pixels, or anti-aliasing leaves hairlines between modules.
        val drawn = ceil(module)
        for (y in 0 until matrix.height) {
            for (x in 0 until matrix.width) {
                if (matrix[x, y].toInt() == 1) {
                    drawRect(Color.Black, Offset(x * module, y * module), Size(drawn, drawn))
                }
            }
        }
    }
}
