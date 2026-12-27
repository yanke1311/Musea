package app.musea.player.ui.components

import androidx.compose.animation.core.*
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.*
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.*
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.unit.*
import app.musea.player.core.*
import app.musea.player.ui.*
import app.musea.player.ui.theme.*
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import musea.core.SearchItem

private val note = PathParser().parsePathString("M12.9 4.9 C13.7 7.9 18.9 7.9 18.9 12.1 C17.8 10.5 16.3 10.4 14.8 9.9 L15.4 15.1 C16 19.5 8.3 21.6 7.1 17.7 C6.2 14.6 9.7 12.6 12.7 13.1 L11.7 6.1 Z").toPath()
private val cloud = PathParser().parsePathString("M15.8 5.3 C14.6 4 12 4.7 11.9 6.7 C11.9 8.1 14.8 12.2 13.6 14.5 C12.7 16.4 9.5 16.3 9.4 13.6 C9.3 11.2 13.2 7.7 16.4 10 C20.2 12.8 17.7 19.1 12.1 19.1 A6.7 6.7 0 0 1 9.1 6.4").toPath()
private val television = PathParser().parsePathString("M7 2 L11 6 M17 2 L13 6 M6 6 H18 Q22 6 22 10 V18 Q22 22 18 22 H6 Q2 22 2 18 V10 Q2 6 6 6 Z M8 12 V15 M16 12 V15").toPath()

@Composable
fun SourceMark(provider: String, diameter: Dp = 16.dp) {
    androidx.compose.foundation.Canvas(Modifier.size(diameter)) {
        scale(size.width / 24f, size.height / 24f, Offset.Zero) {
            val stroke = Stroke(2f, cap = StrokeCap.Round, join = StrokeJoin.Round)
            when (provider) {
                "bilibili" -> drawPath(television, Color(0xffee709a), style = stroke)
                "qqmusic" -> {
                    drawCircle(Color(0xff21c970), 11f, Offset(12f,12f))
                    drawCircle(Color(0xffffdf3a), 5.6f, Offset(10f,10f))
                    drawPath(note, Color.White)
                }
                "netease" -> {
                    drawCircle(Color(0xfffa3c49), 11f, Offset(12f,12f))
                    drawPath(cloud, Color.White, style = stroke)
                }
            }
        }
    }
}

@Composable
fun JoinedAvatar(accounts: List<MuseaCore.Account>) {
    Box(Modifier.size(34.dp).clip(CircleShape)) {
        accounts.forEachIndexed { i, account ->
            val angle = 360f / accounts.size
            val sector = remember(angle, i) { object : Shape {
                override fun createOutline(size: androidx.compose.ui.geometry.Size, layoutDirection: LayoutDirection, density: Density): Outline {
                    val path = Path()
                    path.moveTo(size.width/2,size.height/2)
                    path.arcTo(Rect(Offset.Zero,size), -90f+angle*i, angle+0.2f, false)
                    path.close()
                    return Outline.Generic(path)
                }
            } }
            Box(if (accounts.size == 1) Modifier else Modifier.clip(sector)) { AccountAvatar(account,34.dp) }
        }
    }
}

@Composable
fun SourceTabs(ids: List<String>, selected: String, all: String = "综合推荐", onChange: (String) -> Unit) {
    if (ids.size < 2) return
    val choices = if (all.isBlank()) ids else listOf("") + ids
    val palette = LocalPalette.current
    BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp)
        .clip(RoundedCornerShape(14.dp)).background(Color(0x0b15291d)).padding(3.dp)) {
        val w = maxWidth / choices.size
        val offset by animateDpAsState(w * choices.indexOf(selected).coerceAtLeast(0),
            tween(if (LocalPrefs.current.reduceMotion) 0 else 210), label = "scope")
        Box(Modifier.offset { IntOffset(offset.roundToPx(), 0) }.width(w).height(34.dp).background(Color.White, RoundedCornerShape(11.dp)))
        Row {
            choices.forEach { id ->
                Row(Modifier.width(w).height(34.dp).plainClickable { onChange(id) },
                    horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
                    if (id.isNotEmpty()) { SourceMark(id,15.dp); Spacer(Modifier.width(4.dp)) }
                    Text(when(id) { "" -> all; "bilibili" -> "B 站"; "netease" -> "网易云"; else -> "QQ 音乐" },
                        style = textStyle(if (choices.size>3) 11 else 13, 550, color = if (selected==id) palette.deep else Ink.Text), maxLines = 1)
                }
            }
        }
    }
}

@Composable
fun Skeleton(modifier: Modifier, radius: Dp = 10.dp) {
    val still = LocalPrefs.current.reduceMotion
    var shown by remember { mutableStateOf(false) }
    val clock = remember { mutableFloatStateOf(0f) }
    var origin by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(still) {
        delay(150)
        shown = true
        if (!still) while (true) withFrameMillis { clock.floatValue = (it % 1800L) / 1800f }
    }
    Box(modifier.clip(RoundedCornerShape(radius)).onGloballyPositioned { origin = it.positionInWindow().x }
        .drawWithContent {
            if (shown) {
                drawRect(Color(0xfff4f4f4))
                if (!still) {
                    val x = clock.floatValue * 760.dp.toPx() - 180.dp.toPx() - origin
                    drawRect(Brush.linearGradient(listOf(Color.Transparent, Color.White.copy(alpha=.68f), Color.Transparent),
                        Offset(x,0f), Offset(x+155.dp.toPx(),32.dp.toPx())))
                }
            }
        })
}

@Composable
fun LoadingRows(count: Int = 4) {
    Column(Modifier.fillMaxWidth().padding(horizontal=20.dp)) {
        repeat(count) {
            Row(Modifier.height(64.dp), verticalAlignment=Alignment.CenterVertically) {
                Skeleton(Modifier.size(48.dp))
                Column(Modifier.weight(1f).padding(start=12.dp)) {
                    Skeleton(Modifier.fillMaxWidth(.68f).height(12.dp))
                    Spacer(Modifier.height(9.dp))
                    Skeleton(Modifier.fillMaxWidth(.38f).height(10.dp))
                }
            }
        }
    }
}

@Composable
fun CatalogRow(item: SearchItem, rank: Int? = null) {
    val engine = LocalEngine.current
    val actions = LocalActions.current
    val now = LocalPlayerState.current.now
    val active by MuseaCore.active.collectAsState()
    val bili = item.provider=="bilibili"
    Row(Modifier.padding(horizontal=20.dp),verticalAlignment=Alignment.CenterVertically) {
        if (rank != null) Text(rank.toString().padStart(2,'0'),Modifier.width(30.dp),style=textStyle(13,600,color=LocalPalette.current.deep))
        VideoRow(item.cover,item.title,item.author,
            onClick = { if (item.provider in active) { if (bili) actions.play(item.toVideo()) else engine.playTracks(listOf(item)) } },
            active = if(bili) now.track?.bvid==item.id else now.track?.key==item.key,
            trailing = {
                SourceMark(item.provider)
                if (item.provider !in active) return@VideoRow
                if (bili) MoreButton { actions.openSheet(Sheet.Parts(item.id)) }
                else {
                    GlyphBtn(MuseaIcons.Plus,Ink.Sub,iconSize=16.dp,width=30.dp) {
                        engine.appendTrack(item)
                    }
                    val scope = rememberCoroutineScope()
                    val favorites by MuseaCore.liked.collectAsState()
                    val liked = item.key in favorites
                    GlyphBtn(if(liked) MuseaIcons.HeartFilled else MuseaIcons.Heart, if(liked) Ink.Heart else Ink.Sub, iconSize=18.dp) {
                        scope.launch {
                            try {
                                val added = MuseaCore.library { lib ->
                                    if (lib.isFavorite(item.key)) {lib.removeFavorite(item.key);false}
                                    else {lib.addFavorite(item.toTrack());true}
                                }
                                engine.refreshLiked(item.key, added)
                            } catch(e: Exception) {
                                if(e is kotlinx.coroutines.CancellationException) throw e
                                actions.toast(e.userText())
                            }
                        }
                    }
                }
            })
    }
}
