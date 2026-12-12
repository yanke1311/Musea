package app.musea.player.ui.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

/**
 * 界面图标。路径直接取自交互稿的 SVG（24×24 视窗、圆头圆角描边），保证和设计稿一个样子。
 */
object MuseaIcons {
    private const val STROKE = 1.6f

    private val paths = mapOf(
        "logo" to "M2 10v5m5-9v13m5-16v18m5-16v12m5-9v5",
        // 应用图标上那个 M：左边一竖较高，两个圆弧一高一低。
        "mark" to "M4.5 20V10.5a4 4 0 0 1 8 0v2.5a4 4 0 0 1 8 0V20",
        "home" to "M3 10 12 3l9 7v10H15v-7H9v7H3Z",
        "search" to "M18 10a8 8 0 1 1-16 0 8 8 0 1 1 16 0M16 16l6 6",
        "library" to "M4 4v16M9 4v16M14 5l5 15",
        "heart" to "M12 21C-9 8 6-2 12 7 18-2 33 8 12 21Z",
        "play" to "M6 4Q6 2 8 3L21 11Q22 12 21 13L8 21Q6 22 6 20Z",
        "pause" to "M6 4h4v16H6zM14 4h4v16h-4z",
        "next" to "M4 5l12 7-12 7zM18 5h2v14h-2z",
        "prev" to "M20 5 8 12l12 7zM4 5h2v14H4z",
        "down" to "M5 9l7 7 7-7",
        "more" to "M4 12h.4m7.4 0h.4m7.4 0h.4",
        "queue" to "M3 5h18M3 12h10M3 19h9M17 11l5 4-5 4z",
        "repeat" to "M3 12V9q0-3 3-3h14l-3-3M21 12v3q0 3-3 3H4l3 3",
        "shuffle" to "M3 6h3c5 0 7 12 12 12h3l-3-3m0 6 3-3M3 18h3l4-4m4-5 3-3h4l-3-3m0 6 3-3",
        "lyric" to "M3 4h18v14h-9l-5 4v-4H3zM7 9h10M7 13h6",
        "disc" to "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
        "tune" to "M3 7h5m4 0h9M3 17h10m4 0h4M8 5h4v4H8zM13 15h4v4h-4z",
        "arrow" to "M9 5l7 7-7 7",
        "close" to "M6 6l12 12M18 6 6 18",
        "user" to "M16 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0M4 21a8 7 0 0 1 16 0",
        "paint" to "M12 3a9 9 0 1 0 0 18c4 0-2-6 3-6h3c6 0 3-12-6-12zM6 12h.1M9 8h.1M14 7h.1M18 10h.1",
        "comment" to "M21 11a9 8 0 1 1-16 5L3 21l6-2M3 11a9 8 0 0 1 18 0M8 11h.1m3.9 0h.1m3.9 0h.1",
        "video" to "M2 5h20v14H2zM10 9l5 3-5 3z",
        "parts" to "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
        "order" to "M3 6h17M3 12h17M3 18h17l-3-3m3 3-3 3",
        "one" to "M3 12V9q0-3 3-3h14l-3-3M21 12v3q0 3-3 3H4l3 3M11 11l2-1v4",
        "plus" to "M12 5v14M5 12h14",
        "trash" to "M4 7h16M9 7V4h6v3M6 7l1 14h10l1-14M10 11v6M14 11v6",
    )

    private val cache = HashMap<String, ImageVector>()

    /** 描边图标。filled = true 时改为实心（爱心、导航栏选中态用）。 */
    fun get(name: String, filled: Boolean = false, stroke: Float = STROKE): ImageVector {
        val key = if (filled) "$name#fill" else if (stroke != STROKE) "$name#$stroke" else name
        cache[key]?.let { return it }
        val vector = ImageVector.Builder(name = key, defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f)
            .apply {
                addPath(
                    pathData = addPathNodes(paths.getValue(name)),
                    fill = if (filled) SolidColor(Color.Black) else null,
                    stroke = if (filled) null else SolidColor(Color.Black),
                    strokeLineWidth = stroke,
                    strokeLineCap = StrokeCap.Round,
                    strokeLineJoin = StrokeJoin.Round,
                )
            }
            .build()
        cache[key] = vector
        return vector
    }

    val Logo = get("logo")
    /** 页首的品牌标记，和应用图标是同一个 M。 */
    val LogoMark = get("mark", stroke = 3.4f)
    val Home = get("home")
    val Search = get("search")
    val Library = get("library")

    // 导航栏选中态：描边不变，里面填一层淡色。
    val HomeFilled = get("home", filled = true)
    val SearchFilled = get("search", filled = true)
    val Heart = get("heart")
    val HeartFilled = get("heart", filled = true)
    val Play = get("play", filled = true)
    val Pause = get("pause", filled = true)
    val Next = get("next", filled = true)
    val Prev = get("prev", filled = true)
    val Down = get("down")
    val More = get("more")
    val Queue = get("queue")
    val Order = get("order")
    val Repeat = get("repeat")
    val One = get("one")
    val Shuffle = get("shuffle")
    val Lyric = get("lyric")
    val Tune = get("tune")
    val Arrow = get("arrow")
    val Close = get("close")
    val User = get("user")
    val Paint = get("paint")
    val Comment = get("comment")
    val Video = get("video")
    val Parts = get("parts")
    val Plus = get("plus")
    val Trash = get("trash")
}
