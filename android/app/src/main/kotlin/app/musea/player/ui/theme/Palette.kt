package app.musea.player.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp

/** 一组同色系的六个色阶，和交互稿里的配色抽屉一致。 */
class PaletteFamily(val name: String, val colors: List<Color>)

val PaletteFamilies: List<PaletteFamily> = listOf(
    PaletteFamily("薄荷", listOf(0xFFA1F1C7, 0xFF64EAA0, 0xFF10CE66, 0xFF0BA955, 0xFF038249, 0xFF065C3C).map { Color(it) }),
    PaletteFamily("松石", listOf(0xFF9DE9E4, 0xFF56D4CE, 0xFF1BB9AE, 0xFF08988E, 0xFF08776E, 0xFF134F50).map { Color(it) }),
    PaletteFamily("海蓝", listOf(0xFFA6D7FF, 0xFF6CB6FA, 0xFF2F7DE0, 0xFF2262C7, 0xFF214FA1, 0xFF19386C).map { Color(it) }),
    PaletteFamily("暮紫", listOf(0xFFDAC7FF, 0xFFB498FA, 0xFF8A5CF6, 0xFF7540D4, 0xFF5B32AF, 0xFF402279).map { Color(it) }),
    PaletteFamily("蔷薇", listOf(0xFFFFC5E0, 0xFFFA91BE, 0xFFED589E, 0xFFDA347C, 0xFFAF205E, 0xFF791943).map { Color(it) }),
    PaletteFamily("绯红", listOf(0xFFFFB6BB, 0xFFFF818D, 0xFFEF3E55, 0xFFD62D44, 0xFFAD2339, 0xFF771A31).map { Color(it) }),
    PaletteFamily("暖橙", listOf(0xFFFFD29D, 0xFFFFB45F, 0xFFF08A24, 0xFFD06A14, 0xFFAA4E12, 0xFF793907).map { Color(it) }),
    PaletteFamily("琥珀", listOf(0xFFF8E9A0, 0xFFEFCD57, 0xFFDFAD15, 0xFFB98711, 0xFF926509, 0xFF614508).map { Color(it) }),
    PaletteFamily("岩灰", listOf(0xFFCAD4DF, 0xFFA4B4C5, 0xFF76899D, 0xFF53667C, 0xFF36495F, 0xFF223043).map { Color(it) }),
)

// 艺人头像的取色对（亮色、深色），和桌面端 Theme.qml 的 contentHues 一致。
val ContentHues: List<Pair<Color, Color>> = listOf(
    0xFF35978F to 0xFF1E605C,
    0xFF3F86DD to 0xFF1F5DB4,
    0xFFD35A77 to 0xFFA53A56,
    0xFFD0963C to 0xFF9C6A1D,
    0xFF64779A to 0xFF43536F,
    0xFF4F9E64 to 0xFF2F6E42,
    0xFFBC6043 to 0xFF8A3F28,
    0xFF8A6FD1 to 0xFF5D48A0,
).map { Color(it.first) to Color(it.second) }

/** 按名字哈希取一对颜色，同一个名字永远得到同一组。 */
fun hueFor(name: String): Pair<Color, Color> {
    var hash = 0
    for (ch in name) hash = hash * 31 + ch.code
    return ContentHues[(hash.toUInt() % ContentHues.size.toUInt()).toInt()]
}

/** 不随配色变化的固定颜色。 */
object Ink {
    val Page = Color(0xFFFDFCF9)
    val Text = Color(0xFF1F2422)
    val Sub = Color(0xFF72766F)
    val MetaAction = Color(0xFF68716C)
    val RowAction = Color(0xFF696F69)
    val Heart = Color(0xFFE65265)
    val AccountText = Color(0xFF33423B)

    val PlayerBg = Color(0xFF21191A)
    val PlayerText = Color(0xFFFFFAF3)
    val PlayerHeart = Color(0xFFFF978A)
    val RoundBg = Color(0xFFFFFAF5)
    val RoundFg = Color(0xFF302120)
    val HeroPlaceholder = Color(0xFF17221D)
    val EyebrowIcon = Color(0xFFF2E6BB)
}

/** 当前配色；组件从这里取，不逐层传。 */
val LocalPalette = androidx.compose.runtime.staticCompositionLocalOf { MuseaPalette.Default }

/**
 * 当前配色。派生颜色和交互稿里的 CSS 一致：
 * deep = 强调色 57% + #09261C，tint = 强调色 9% + 白，paper = 强调色 3% + #f9faf9。
 */
@Immutable
class MuseaPalette(val accent: Color, val family: Int, val tone: Int) {
    val deep: Color = lerp(accent, Color(0xFF09261C), 0.43f)
    val tint: Color = lerp(Color.White, accent, 0.09f)
    val paper: Color = lerp(Color(0xFFF9FAF9), accent, 0.03f)
    val onPaper: Color = Ink.Text

    /** 浅色页面的背景：左上角一层淡淡的强调色，下面是纸白。 */
    fun pageBrush(size: androidx.compose.ui.geometry.Size): Brush {
        val end = Offset(size.width * 0.45f, size.height)
        return Brush.linearGradient(
            colorStops = arrayOf(0f to tint, 0.26f to tint.copy(alpha = 0f), 1f to Color.Transparent),
            start = Offset.Zero,
            end = end,
        )
    }

    companion object {
        val Default = MuseaPalette(PaletteFamilies[0].colors[2], 0, 2)

        fun of(family: Int, tone: Int): MuseaPalette {
            val f = PaletteFamilies[family.coerceIn(0, PaletteFamilies.lastIndex)]
            return MuseaPalette(f.colors[tone.coerceIn(0, f.colors.lastIndex)], family, tone)
        }
    }
}

/** 秒数或 "h:mm:ss" 格式的时长转成界面用的写法。 */
fun formatClock(totalSeconds: Long): String {
    if (totalSeconds <= 0) return "--:--"
    val h = totalSeconds / 3600
    val m = totalSeconds / 60 % 60
    val s = totalSeconds % 60
    return if (h > 0) "%d:%02d:%02d".format(h, m, s) else "%d:%02d".format(m, s)
}
