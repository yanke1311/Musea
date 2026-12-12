package app.musea.player.ui.player

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import androidx.core.graphics.createBitmap
import coil3.size.Size
import coil3.transform.Transformation
import kotlin.math.exp
import kotlin.math.min

// Coil runs this once per cached cover, independent of display resolution and Android API.
internal object BackdropBlur : Transformation() {
    override val cacheKey = "musea.backdrop.v1"
    private const val SIDE = 96
    private const val SIGMA = 7.0
    private const val RADIUS = 21
    private val weights = DoubleArray(RADIUS * 2 + 1) {
        val d = it - RADIUS
        exp(-d * d / (2 * SIGMA * SIGMA))
    }.let { raw ->
        val sum = raw.sum()
        FloatArray(raw.size) { (raw[it] / sum).toFloat() }
    }

    override suspend fun transform(input: Bitmap, size: Size): Bitmap {
        val side = min(input.width, input.height)
        val x = (input.width - side) / 2
        val y = (input.height - side) / 2
        val output = createBitmap(SIDE, SIDE)
        Canvas(output).drawBitmap(input, Rect(x, y, x + side, y + side),
            Rect(0, 0, SIDE, SIDE), Paint(Paint.FILTER_BITMAP_FLAG))
        val pixels = IntArray(SIDE * SIDE)
        val temp = IntArray(pixels.size)
        output.getPixels(pixels, 0, SIDE, 0, 0, SIDE, SIDE)
        blurAndTranspose(pixels, temp)
        blurAndTranspose(temp, pixels)
        output.setPixels(pixels, 0, SIDE, 0, 0, SIDE, SIDE)
        return output
    }

    // Transpose on write so both Gaussian passes read contiguous rows.
    private fun blurAndTranspose(src: IntArray, dst: IntArray) {
        for (y in 0 until SIDE) for (x in 0 until SIDE) {
            var r = 0.5f
            var g = 0.5f
            var b = 0.5f
            for (i in weights.indices) {
                val pixel = src[y * SIDE + (x + i - RADIUS).coerceIn(0, SIDE - 1)]
                val weight = weights[i]
                r += ((pixel shr 16) and 255) * weight
                g += ((pixel shr 8) and 255) * weight
                b += (pixel and 255) * weight
            }
            dst[x * SIDE + y] = android.graphics.Color.rgb(r.toInt(), g.toInt(), b.toInt())
        }
    }
}
