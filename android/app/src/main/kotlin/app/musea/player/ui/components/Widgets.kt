package app.musea.player.ui.components

import androidx.compose.animation.SharedTransitionScope
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.sp
import app.musea.player.ui.theme.Ink
import app.musea.player.ui.theme.LocalPalette
import app.musea.player.ui.theme.MuseaIcons
import app.musea.player.ui.theme.MuseaPalette

/** 封面共享元素过渡用：列表里的小封面展开成播放页的大封面。 */
val LocalMainVisible = compositionLocalOf { true }
val LocalSharedScope = compositionLocalOf<SharedTransitionScope?> { null }

/**
 * 字号支持半号的版本（10.5sp 这种）。lineHeight 是字号的倍数（1.45 就是 1.45 倍行高），
 * 对应交互稿 CSS 里的 line-height 写法。
 */
fun textStyle(size: Float, weight: Int = 400, lineHeight: Float? = null, spacing: Float = 0f, color: Color): TextStyle =
    TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontSize = size.sp,
        fontWeight = FontWeight(weight),
        lineHeight = if (lineHeight != null) (size * lineHeight).sp else TextUnit.Unspecified,
        letterSpacing = spacing.sp,
        color = color,
    )

fun textStyle(size: Int, weight: Int = 400, lineHeight: Float? = null, spacing: Float = 0f, color: Color): TextStyle =
    textStyle(size.toFloat(), weight, lineHeight, spacing, color)

/** 没有点击水波的可点击修饰符：交互稿的按压反馈是整体变淡，不用 ripple。 */
fun Modifier.plainClickable(enabled: Boolean = true, onClick: () -> Unit): Modifier =
    clickable(enabled = enabled, interactionSource = null, indication = null, onClick = onClick)

@Composable
fun Modifier.favoritePulse(favorite: Boolean): Modifier {
    if (app.musea.player.ui.LocalPrefs.current.reduceMotion) return this
    val scale = remember { androidx.compose.animation.core.Animatable(1f) }
    var previous by remember { mutableStateOf(favorite) }
    androidx.compose.runtime.LaunchedEffect(favorite) {
        val pulse = favorite && !previous
        previous = favorite
        if (pulse) scale.animateTo(1.16f, androidx.compose.animation.core.tween(95))
        scale.animateTo(1f, androidx.compose.animation.core.spring(dampingRatio = 0.62f))
    }
    return graphicsLayer {
        scaleX = scale.value
        scaleY = scale.value
    }
}

/** 一个图标按钮。width/height 是占位和可点区域，iconSize 是图标本身。 */
@Composable
fun GlyphBtn(
    icon: ImageVector,
    tint: Color,
    modifier: Modifier = Modifier,
    iconSize: Dp = 22.dp,
    width: Dp = 40.dp,
    height: Dp = 40.dp,
    enabled: Boolean = true,
    onClick: (() -> Unit)? = null,
) {
    Box(
        modifier
            .width(width)
            .height(height)
            .then(if (onClick != null) Modifier.plainClickable(enabled = enabled, onClick = onClick) else Modifier),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            icon,
            contentDescription = null,
            tint = if (enabled) tint else tint.copy(alpha = tint.alpha * 0.38f),
            modifier = Modifier.size(iconSize),
        )
    }
}

/** 4dp 细轨道、11dp 圆点的进度条。时长未知时禁用，只显示占位。 */
@Composable
fun ThinSlider(
    positionMs: Long,
    durationMs: Long,
    onSeek: (Long) -> Unit,
    modifier: Modifier = Modifier,
) {
    val enabled = durationMs > 0
    val fraction = if (enabled) (positionMs.toFloat() / durationMs).coerceIn(0f, 1f) else 0f
    var dragging by remember { mutableStateOf<Float?>(null) }
    var widthPx by remember { mutableIntStateOf(0) }
    val shown = dragging ?: fraction
    val thumbRadius = with(LocalDensity.current) { 5.5.dp.toPx() }

    fun fractionAt(x: Float): Float = if (widthPx <= 0) 0f else (x / widthPx).coerceIn(0f, 1f)

    val gesture = if (enabled) {
        Modifier
            .onSizeChanged { widthPx = it.width }
            .pointerInput(durationMs) {
                detectHorizontalDragGestures(
                    onDragStart = { offset -> dragging = fractionAt(offset.x) },
                    onDragEnd = {
                        dragging?.let { onSeek((it * durationMs).toLong()) }
                        dragging = null
                    },
                    onDragCancel = { dragging = null },
                ) { change, _ ->
                    change.consume()
                    dragging = fractionAt(change.position.x)
                }
            }
            .pointerInput(durationMs) {
                detectTapGestures { offset -> onSeek((fractionAt(offset.x) * durationMs).toLong()) }
            }
    } else {
        Modifier
    }

    Box(modifier.fillMaxWidth().height(24.dp).then(gesture)) {
        Box(
            Modifier
                .align(Alignment.CenterStart)
                .fillMaxWidth()
                .height(4.dp)
                .clip(RoundedCornerShape(4.dp))
                .background(Color.White.copy(alpha = if (enabled) 0.27f else 0.22f)),
        )
        if (shown > 0f) {
            Box(
                Modifier
                    .align(Alignment.CenterStart)
                    .fillMaxWidth(shown)
                    .height(4.dp)
                    .clip(RoundedCornerShape(4.dp))
                    .background(Color.White),
            )
        }
        if (enabled) {
            Box(
                Modifier
                    .align(Alignment.CenterStart)
                    .offset { IntOffset((shown * widthPx - thumbRadius).toInt(), 0) }
                    .size(11.dp)
                    .clip(CircleShape)
                    .background(Color.White),
            )
        }
    }
}

/** 分区标题行：「音乐精选 … 全部 ›」。 */
@Composable
fun SectionHeader(
    title: String,
    modifier: Modifier = Modifier,
    actionLabel: String? = null,
    actionIcon: ImageVector? = MuseaIcons.Arrow,
    onAction: (() -> Unit)? = null,
) {
    Row(modifier.fillMaxWidth().height(46.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(
            title,
            style = textStyle(if (title.length > 8) 18 else 19, 650, 1.3f, spacing = -0.18f, color = Ink.Text),
            modifier = Modifier.weight(1f),
        )
        if (onAction == null) return@Row
        if (actionLabel != null) {
            Row(
                Modifier.plainClickable(onClick = onAction).height(40.dp).padding(start = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(actionLabel, style = textStyle(12.5f, 450, color = Ink.MetaAction))
                actionIcon?.let { Icon(it, null, tint = Ink.MetaAction, modifier = Modifier.padding(start = 4.dp).size(16.dp)) }
            }
        } else {
            actionIcon?.let { GlyphBtn(it, Ink.MetaAction, iconSize = 17.dp, onClick = onAction) }
        }
    }
}

/** 空状态、失败、需要登录等提示卡。 */
@Composable
fun StateCard(
    icon: ImageVector,
    title: String,
    description: String,
    actionLabel: String?,
    onAction: () -> Unit,
    modifier: Modifier = Modifier,
    dark: Boolean = false,
) {
    val palette: MuseaPalette = LocalPalette.current
    val text = if (dark) Ink.PlayerText else Ink.Text
    val glyphBg = if (dark) Color.White.copy(alpha = 0.09f) else palette.tint
    val glyphFg = if (dark) Color.White else palette.deep
    val buttonBg = if (dark) Color(0xFFFFFCF3) else palette.deep
    val buttonFg = if (dark) Color(0xFF30231D) else Color.White

    Column(
        modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 36.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.size(62.dp).clip(RoundedCornerShape(23.dp)).background(glyphBg), contentAlignment = Alignment.Center) {
            Icon(icon, null, tint = glyphFg, modifier = Modifier.size(28.dp))
        }
        Text(title, style = textStyle(18, 600, color = text), modifier = Modifier.padding(top = 19.dp))
        Text(
            description,
            style = textStyle(13, 400, 1.7f, color = text.copy(alpha = 0.73f)),
            textAlign = TextAlign.Center,
            modifier = Modifier.padding(top = 8.dp).widthIn(max = 230.dp),
        )
        if (actionLabel != null) {
            Box(
                Modifier
                    .padding(top = 19.dp)
                    .clip(RoundedCornerShape(24.dp))
                    .background(buttonBg)
                    .plainClickable(onClick = onAction)
                    .padding(horizontal = 20.dp, vertical = 10.dp),
            ) {
                Text(actionLabel, style = textStyle(13, 500, color = buttonFg))
            }
        }
    }
}

/** 底部抽屉：顶部 27dp 圆角、纸白底色、顶部一条小把手。 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MuseaSheet(onDismiss: () -> Unit, content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) {
    val palette = LocalPalette.current
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = state,
        containerColor = palette.paper,
        scrimColor = Color(0x66080C0A),
        shape = RoundedCornerShape(topStart = 27.dp, topEnd = 27.dp),
        dragHandle = {
            Box(
                Modifier.padding(top = 8.dp).size(width = 34.dp, height = 4.dp)
                    .clip(RoundedCornerShape(5.dp))
                    .background(Ink.Text.copy(alpha = 0.25f)),
            )
        },
    ) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp).padding(bottom = 30.dp)) { content() }
    }
}

/** 抽屉标题行：标题 + 右侧附加内容。 */
@Composable
fun SheetHeader(title: String, trailing: (@Composable () -> Unit)? = null) {
    Row(Modifier.fillMaxWidth().height(62.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, style = textStyle(20, 600, spacing = -0.5f, color = Ink.Text), modifier = Modifier.weight(1f))
        trailing?.invoke()
    }
}
