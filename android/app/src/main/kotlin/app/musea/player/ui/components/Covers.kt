package app.musea.player.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.musea.player.ui.theme.Ink
import app.musea.player.ui.theme.hueFor
import coil3.compose.AsyncImage

/**
 * 封面图。B 站图床要带 Referer，由全局 ImageLoader 统一加上。
 * sharedKey 非空时参与「小封面展开成播放页大封面」的过渡。
 */
@Composable
fun Cover(
    url: String?,
    modifier: Modifier = Modifier,
    shape: Shape = androidx.compose.ui.graphics.RectangleShape,
    scale: ContentScale = ContentScale.Crop,
    alignment: Alignment = Alignment.Center,
    sharedKey: Any? = null,
) {
    val shared = LocalSharedScope.current
    var base = modifier
    if (sharedKey != null && shared != null &&
        (sharedKey == app.musea.player.ui.player.NowCoverKey || sharedKey == app.musea.player.ui.LocalCoverOrigin.current.value)
    ) {
        val state = with(shared) { rememberSharedContentState(sharedKey) }
        // 过渡期间不按父布局裁剪，否则封面飞出小播放条的部分会被切掉。
        val visible = LocalMainVisible.current
        base = with(shared) {
            base.sharedElementWithCallerManagedVisibility(
                state, visible,
                boundsTransform = { _, _ -> androidx.compose.animation.core.tween(app.musea.player.ui.player.CoverDuration) },
                clipInOverlayDuringTransition = OverlayClip(RectangleShape),
            )
        }
    }
    var loading by remember(url) { mutableStateOf(!url.isNullOrBlank()) }
    Box(base.clip(shape)) {
        AsyncImage(
            model = url?.takeIf { it.isNotBlank() },
            onSuccess = { loading = false },
            onError = { loading = false },
            contentDescription = null,
            contentScale = scale,
            alignment = alignment,
            modifier = Modifier.matchParentSize().background(if (loading) Color.Transparent else Ink.HeroPlaceholder),
        )
        if (loading) Skeleton(Modifier.matchParentSize(), 0.dp)
    }
}

/** 艺人头像：首字 + 按名字哈希取的渐变底色，和桌面端同一套规则。 */
@Composable
fun Avatar(name: String, modifier: Modifier = Modifier, size: Dp = 54.dp) {
    val (top, deep) = hueFor(name)
    Box(
        modifier
            .size(size)
            .clip(CircleShape)
            .drawBehind {
                drawRect(
                    Brush.linearGradient(
                        colorStops = arrayOf(0.18f to top, 1f to deep),
                        start = Offset.Zero,
                        end = Offset(this.size.width, this.size.height),
                    ),
                )
                drawRect(
                    Brush.radialGradient(
                        colors = listOf(Color.White.copy(alpha = 0.32f), Color.Transparent),
                        center = Offset(this.size.width * 0.24f, this.size.height * 0.08f),
                        radius = this.size.width * 0.8f,
                    ),
                )
            },
        contentAlignment = Alignment.Center,
    ) {
        Text(
            name.firstOrNull()?.uppercase().orEmpty(),
            style = TextStyle(fontSize = (size.value * 0.39f).sp, fontWeight = FontWeight.W600, fontFamily = FontFamily.Serif, color = Color.White),
        )
    }
}

@Composable
fun AccountAvatar(account: app.musea.player.core.MuseaCore.Account, size: Dp) {
    Box(Modifier.size(size).clip(CircleShape)) {
        Avatar(account.name, size = size)
        if (account.face.isNotBlank()) {
            AsyncImage(
                model = account.face,
                contentDescription = "账号头像",
                contentScale = ContentScale.Crop,
                modifier = Modifier.matchParentSize(),
            )
        }
    }
}
