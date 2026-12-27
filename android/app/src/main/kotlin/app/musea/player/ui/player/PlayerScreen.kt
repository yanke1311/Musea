package app.musea.player.ui.player

import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.activity.compose.BackHandler
import androidx.compose.animation.Crossfade
import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import app.musea.player.core.TrackInfo
import app.musea.player.playback.NowPlaying
import app.musea.player.playback.PlayerUiState
import app.musea.player.ui.LocalActions
import app.musea.player.ui.LocalEngine
import app.musea.player.ui.LocalPlayerState
import app.musea.player.ui.Sheet
import app.musea.player.ui.components.Cover
import app.musea.player.ui.components.GlyphBtn
import app.musea.player.ui.components.favoritePulse
import app.musea.player.playback.Progress
import androidx.compose.runtime.State
import app.musea.player.ui.components.LocalSharedScope
import app.musea.player.ui.components.ThinSlider
import app.musea.player.ui.components.plainClickable
import app.musea.player.ui.components.textStyle
import app.musea.player.ui.theme.Ink
import app.musea.player.ui.theme.MuseaIcons
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import coil3.request.transformations
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import kotlinx.coroutines.launch
import musea.core.PlayOrder
import musea.core.PlayState

/** 小播放条的封面和播放页的大封面共用这个键，展开时封面从小的长成大的。 */
internal const val CoverDuration = 360
const val NowCoverKey = "cover-now"

/**
 * 播放页：整屏深色，封面铺满宽度、上下融进背景，下半部分是曲目信息和控制。
 * core 仍是唯一的推进者，这里只读播放状态并调用引擎。
 */
@Composable
fun PlayerScreen(shown: Boolean, contentVisible: Boolean, onClose: () -> Unit, modifier: Modifier = Modifier) {
    val state = LocalPlayerState.current
    val engine = LocalEngine.current
    val actions = LocalActions.current
    val track = state.now.track
    if (track == null) {
        Box(modifier.fillMaxSize().background(Ink.PlayerBg))
        return
    }
    var lyrics by rememberSaveable(track.key) { mutableStateOf(false) }
    var retry by remember { mutableStateOf(0) }
    val captions = if (contentVisible) rememberLyrics(track, retry) else Lyrics()
    val progress = if (contentVisible) engine.progress.collectAsStateWithLifecycle()
        else remember(track) { mutableStateOf(engine.progress.value) }
    val offset = (app.musea.player.ui.LocalPrefs.current.lyricOffset * 1000).toLong()
    val active by remember(captions, offset, progress) {
        androidx.compose.runtime.derivedStateOf { captions.lines.activeAt(progress.value.positionMs - offset) }
    }
    val scope = rememberCoroutineScope()
    val dismissAt = with(LocalDensity.current) { 150.dp.toPx() }
    var dragPx by remember { mutableFloatStateOf(0f) }
    val settle = remember { Animatable(0f) }
    fun rebound() {
        val distance = dragPx
        scope.launch {
            settle.snapTo(distance)
            dragPx = 0f
            settle.animateTo(0f, androidx.compose.animation.core.spring(stiffness = 480f, dampingRatio = 0.92f))
        }
    }

    androidx.compose.runtime.LaunchedEffect(contentVisible) {
        if (!contentVisible) {
            lyrics = false
            dragPx = 0f
            settle.snapTo(0f)
        }
    }
    BackHandler(enabled = shown) { if (lyrics) lyrics = false else onClose() }

    BoxWithConstraints(
        modifier
            .fillMaxSize()
            .offset { IntOffset(0, (dragPx + settle.value).toInt()) }
            .pointerInput(lyrics, dismissAt) {
                if (lyrics) {
                    // 歌词行和控件优先处理点击，列表滚动会取消这次轻点。
                    detectTapGestures(onTap = { lyrics = false })
                    return@pointerInput
                }
                detectVerticalDragGestures(
                    onDragStart = {
                        scope.launch {
                            settle.stop()
                            dragPx += settle.value
                            settle.snapTo(0f)
                        }
                    },
                    onDragEnd = { if (dragPx > dismissAt) onClose() else rebound() },
                    onDragCancel = { rebound() },
                ) { change, amount ->
                    change.consume()
                    dragPx = (dragPx + amount).coerceAtLeast(0f)
                }
            },
    ) {
        val reduced = app.musea.player.ui.LocalPrefs.current.reduceMotion
        val landscapeVideo = track.isMv && maxWidth > maxHeight
        Crossfade(track.cover, animationSpec = tween(if (reduced) 0 else 280), label = "backdrop") { Backdrop(it) }

        if (lyrics) Box(Modifier.fillMaxSize().drawWithCache {
            val wash = Brush.verticalGradient(
                0f to Color(0x5920120E), 0.21f to Color(0x79150E0B),
                0.46f to Color(0x52686165), 1f to Color(0xBC231F22),
            )
            onDrawBehind { drawRect(wash) }
        })

        // 屏幕矮的时候按交互稿的档位收紧：歌词区变矮、标题和圆形按钮变小。
        val compact = maxHeight < 750.dp
        val verseHeight = when {
            maxHeight < 620.dp -> 0.dp
            maxHeight < 740.dp -> 36.dp
            else -> 74.dp
        }
        val shortScreen = maxHeight < 730.dp
        val normal = if (shortScreen) 25 else 27
        val long = if (shortScreen) 19 else 22
        // 播放页左右留白：交互稿是 6.3vw + 3px。
        val inset = maxWidth * 0.063f + 3.dp
        // 底部留白：至少 29dp，大屏取高度的 4.4%。
        val bottomSpace = maxOf(29.dp, maxHeight * 0.044f)
        val partLabel = state.now.partLabel

        if (landscapeVideo) {
            Box(Modifier.fillMaxSize().background(Color.Black)) {
                if (shown) EmbeddedVideo(track.key)
                Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth().navigationBarsPadding()
                    .background(Color(0x66000000)).padding(horizontal = 26.dp, vertical = 6.dp)) {
                    Timeline(true, progress)
                    Controls(state, 48.dp)
                }
                GlyphBtn(MuseaIcons.Down, Color.White, Modifier.statusBarsPadding(), onClick = onClose)
            }
            return@BoxWithConstraints
        }
        Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
            PlayerBar(
                track = track,
                onBack = { if (lyrics) lyrics = false else onClose() },
                onInfo = { actions.openSheet(if (track.bvid.isNotEmpty()) Sheet.Parts(track.bvid) else Sheet.Videos(track.key, track.up.substringBefore(" / ") + " " + track.name.substringBefore("("))) },
            )
            Crossfade(lyrics, Modifier.weight(1f), tween(if (reduced) 0 else 190), label = "lyrics") { showLyrics ->
                if (showLyrics) {
                    LyricsPane(
                        track = track,
                        favorite = state.now.favorite,
                        captions = captions,
                        active = active,
                        onLogin = {
                            if (captions.failed) retry++ else actions.openSheet(Sheet.Login)
                        },
                        modifier = Modifier.fillMaxSize(),
                    )
                } else {
                    // 封面、留白和歌曲信息共用点击区域，内部按钮优先处理自己的点击。
                    Column(Modifier.fillMaxSize().plainClickable(enabled = !track.isMv) { lyrics = true }) {
                        Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
                            CoverStage(track, shown)
                        }
                        Column(Modifier.padding(horizontal = inset)) {
                            SongInfo(track, normal, long, partLabel, state.now.favorite)
                            Verse(state, verseHeight, captions, active)
                        }
                    }
                }
            }
            Column(Modifier.padding(horizontal = inset).padding(bottom = bottomSpace)) {
                Timeline(compact, progress)
                Controls(
                    state = state,
                    roundSize = if (compact) 56.dp else 70.dp,
                    modifier = Modifier.padding(top = if (compact) 17.dp else 24.dp, bottom = 4.dp),
                )
            }
        }
    }
}

@Composable
private fun Timeline(compact: Boolean, value: State<Progress>) {
    val engine = LocalEngine.current
    val progress by value
    ThinSlider(
        positionMs = progress.positionMs,
        durationMs = progress.durationMs,
        onSeek = engine::seekTo,
        modifier = Modifier.padding(top = if (compact) 16.dp else 20.dp),
    )
    val timeStyle = textStyle(12, 500, spacing = 0.12f, color = Ink.PlayerText.copy(alpha = 0.76f)).copy(fontFeatureSettings = "tnum")
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        Text(clock(progress.positionMs / 1000), style = timeStyle)
        Text(if (progress.durationMs > 0) clock(progress.durationMs / 1000) else "--:--", style = timeStyle)
    }
}

private fun backdropRequest(context: android.content.Context, cover: String) =
    ImageRequest.Builder(context).data(cover).size(144, 144).transformations(BackdropBlur).build()

private val NowPlaying.partLabel: String
    get() = if (partIndex != null && partCount != null) "P$partIndex / $partCount" else ""

/** 整屏的封面模糊背景，上面压两层渐变，保证白色文字读得清。 */
@Composable
private fun Backdrop(cover: String) {
    val context = LocalContext.current
    val request = remember(context, cover) {
        backdropRequest(context, cover)
    }
    val muted = remember { ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(0.46f) }) }
    Box(Modifier.fillMaxSize().background(Ink.PlayerBg)) {
        AsyncImage(
            model = request,
            contentDescription = null,
            contentScale = ContentScale.Crop,
            colorFilter = muted,
            alpha = 0.82f,
            modifier = Modifier.fillMaxSize(),
        )
        Box(
            Modifier.fillMaxSize().drawWithCache {
                // 165deg：从左上略偏，到右下。
                val dx = 0.259f
                val dy = 0.966f
                val half = (size.width * dx + size.height * dy) / 2f
                val centerX = size.width / 2f
                val centerY = size.height / 2f
                val shade = Brush.linearGradient(
                    colorStops = arrayOf(
                        0f to Color(0x76100705),
                        0.34f to Color(0x7B271B18),
                        0.72f to Color(0xB5140E0D),
                        1f to Color(0xF0100D0E),
                    ),
                    start = Offset(centerX - dx * half, centerY - dy * half),
                    end = Offset(centerX + dx * half, centerY + dy * half),
                )
                val warm = Brush.radialGradient(
                    colors = listOf(Color(0x10FFE0BC), Color.Transparent),
                    center = Offset(size.width * 0.08f, size.height * 0.08f),
                    radius = size.width * 0.72f,
                )
                onDrawBehind {
                    drawRect(shade)
                    drawRect(warm)
                }
            },
        )
    }
}

@Composable
private fun PlayerBar(track: TrackInfo, onBack: () -> Unit, onInfo: () -> Unit) {
    val tone = Ink.PlayerText.copy(alpha = 0.89f)
    Row(
        Modifier.fillMaxWidth().height(54.dp).padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        GlyphBtn(MuseaIcons.Down, Ink.PlayerText, iconSize = 22.dp, width = 44.dp, height = 44.dp, onClick = onBack)
        Row(
            Modifier.weight(1f).height(44.dp).plainClickable(onClick = onInfo),
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(MuseaIcons.Parts, null, tint = tone, modifier = Modifier.size(15.dp))
            val label = if (track.bvid.isBlank()) app.musea.player.core.providerName(track.provider) + " · 相关视频" else if (track.isPart) "选集" else "视频信息"
            Text(label, style = textStyle(13, 500, color = tone), modifier = Modifier.padding(start = 6.dp))
        }
        GlyphBtn(MuseaIcons.More, Ink.PlayerText, iconSize = 22.dp, width = 44.dp, height = 44.dp, onClick = onInfo)
    }
}

@OptIn(ExperimentalSharedTransitionApi::class)
@Composable
private fun CoverStage(track: TrackInfo, shown: Boolean) {
    val shared = LocalSharedScope.current
    var preview by remember(track.key, shown) { mutableStateOf(track.isMv && shown) }
    BackHandler(enabled = preview) { preview = false }
    val reduced = app.musea.player.ui.LocalPrefs.current.reduceMotion
    val coverModifier = if (shared != null) {
        // 过渡期间不按父布局裁剪，否则封面飞出小播放条的部分会被切掉。
        with(shared) {
            Modifier.sharedElementWithCallerManagedVisibility(
                rememberSharedContentState(app.musea.player.ui.LocalCoverOrigin.current.value), shown,
                boundsTransform = { _, _ -> tween(CoverDuration) },
                clipInOverlayDuringTransition = OverlayClip(RectangleShape),
            )
        }
    } else {
        Modifier
    }
    val coverMask = remember {
        Brush.verticalGradient(
            0f to Color.Transparent,
            0.13f to Color.Black,
            0.78f to Color.Black,
            1f to Color.Transparent,
        )
    }

    BoxWithConstraints(Modifier.fillMaxWidth().aspectRatio(16f / 9f)) {
        Crossfade(track.cover, modifier = coverModifier.matchParentSize(),
            animationSpec = tween(if (reduced) 0 else 280), label = "art") { url ->
            AsyncImage(
                model = url,
                contentDescription = "封面",
                contentScale = ContentScale.Fit,
                modifier = Modifier.fillMaxSize()
                    .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                    .drawWithContent {
                        drawContent()
                        drawRect(coverMask, blendMode = BlendMode.DstIn)
                    },
            )
        }
        if (preview && shown) {
            if (track.isMv) EmbeddedVideo(track.key) else Preview(track) { preview = false }
        }
        if (track.isMv || track.bvid.isNotEmpty()) Row(
            Modifier
                .align(Alignment.BottomEnd)
                .offset(x = -maxWidth * 0.07f, y = -maxHeight * 0.09f)
                .heightIn(min = 32.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(Color(0x99100C0B))
                .border(1.dp, Color.White.copy(alpha = 0.16f), RoundedCornerShape(12.dp))
                .plainClickable { preview = !preview }
                .padding(horizontal = 11.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(MuseaIcons.Video, null, tint = Color.White, modifier = Modifier.size(16.dp))
            Text(if (preview) "封面" else if (track.isMv) "视频" else "原视频", style = textStyle(12, 400, color = Color.White), modifier = Modifier.padding(start = 6.dp))
        }
    }
}

@Composable
private fun HeartAndComment(favorite: Boolean, onComment: () -> Unit) {
    val engine = LocalEngine.current
    // 交互稿里这一列贴着右边缘往外出 7px，图标的视觉重心才对齐。
    Row(Modifier.offset(x = 7.dp)) {
        GlyphBtn(if (favorite) MuseaIcons.HeartFilled else MuseaIcons.Heart, Ink.PlayerHeart, modifier = Modifier.favoritePulse(favorite), iconSize = 22.dp, width = 40.dp, height = 40.dp) {
            engine.toggleFavorite()
        }
        if (LocalPlayerState.current.now.track?.bvid?.isNotEmpty() == true) GlyphBtn(MuseaIcons.Comment, Ink.PlayerText.copy(alpha = 0.85f), iconSize = 22.dp, width = 40.dp, height = 40.dp, onClick = onComment)
    }
}

@Composable
private fun SongInfo(track: TrackInfo, normal: Int, long: Int, partLabel: String, favorite: Boolean) {
    val actions = LocalActions.current
    // 换歌时标题区域交叉淡入，对应交互稿 280ms 的换曲过渡。
    val reduced = app.musea.player.ui.LocalPrefs.current.reduceMotion
    Crossfade(targetState = track, animationSpec = tween(if (reduced) 0 else 280), label = "song") { current ->
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                val isLong = current.name.length > 13
                Text(
                    current.name,
                    style = textStyle(
                        if (isLong) long else normal,
                        if (isLong) 600 else 620,
                        if (isLong) 1.33f else 1.22f,
                        spacing = if (isLong) -0.15f else -0.55f,
                        color = Ink.PlayerText,
                    ).copy(fontFamily = if (isLong) FontFamily.SansSerif else FontFamily.Serif),
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(top = 4.dp),
                )
                // 「UP · 栏目 · P1 / N」：栏目名可能很长，只让它省略，前后两段保持完整。
                val metaStyle = textStyle(14, 450, 1.35f, color = Ink.PlayerText.copy(alpha = 0.78f))
                Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    app.musea.player.ui.components.SourceMark(current.provider)
                    Spacer(Modifier.width(6.dp))
                    Text(current.upLine, style = metaStyle, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                    if (current.bvid.isNotEmpty() && current.series.isNotBlank() && (partLabel.isBlank() || current.upLine.length + current.series.length <= 14)) {
                        Text("　·　${current.series}", style = metaStyle, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                    }
                    if (partLabel.isNotBlank()) {
                        Text("　·　$partLabel", style = metaStyle, maxLines = 1, softWrap = false)
                    }
                }
            }
            HeartAndComment(favorite, onComment = { actions.openSheet(Sheet.Comments(current.bvid)) })
        }
    }
}

/** 封面下方的两行字幕位。字幕要登录后才有，这里先给出入口；放失败了在这里给重试。 */
@Composable
private fun Verse(state: PlayerUiState, height: Dp, captions: Lyrics, active: Int) {
    val engine = LocalEngine.current
    if (height <= 0.dp) return
    val box = Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 4.dp).height(height)

    if (state.now.state == PlayState.FAILED) {
        Row(box, verticalAlignment = Alignment.CenterVertically) {
            Text(
                state.message.ifBlank { "这一首放不了" },
                style = textStyle(13, 400, 1.5f, color = Ink.PlayerText.copy(alpha = 0.8f)),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            Text(
                "重试",
                style = textStyle(13, 500, color = Color.White),
                modifier = Modifier
                    .padding(start = 12.dp)
                    .clip(RoundedCornerShape(24.dp))
                    .background(Color.White.copy(alpha = 0.14f))
                    .plainClickable { engine.retry() }
                    .padding(horizontal = 16.dp, vertical = 8.dp),
            )
        }
        return
    }

    if (state.now.track?.isMv == true) return
    if (captions.lines.isEmpty() && !captions.login && !captions.failed && state.now.state != PlayState.LOADING) {
        Box(box, contentAlignment = Alignment.CenterStart) {
            Text(captions.message, style = textStyle(14, 400, 1.4f, color = Ink.PlayerText.copy(alpha = 0.63f)))
        }
        return
    }
    Column(box, verticalArrangement = Arrangement.Center) {
        if (captions.label.isNotEmpty()) Text(captions.label, style = textStyle(12, 500, spacing = 0.45f, color = Ink.PlayerText.copy(alpha = 0.63f)))
        val loading = state.now.state == PlayState.LOADING
        Row(
            Modifier.padding(top = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                if (loading) "正在加载…" else captions.lines.getOrNull(active)?.text ?: if (captions.lines.isEmpty()) captions.message else "♪",
                style = textStyle(16, 500, spacing = 0.3f, color = Ink.PlayerText.copy(alpha = if (loading) 0.62f else 0.9f)),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (!loading) {
                Text("›", style = textStyle(16, 500, color = Ink.PlayerText.copy(alpha = 0.62f)), modifier = Modifier.padding(start = 6.dp))
            }
        }
    }
}

@Composable
private fun Controls(state: PlayerUiState, roundSize: Dp, modifier: Modifier = Modifier) {
    val engine = LocalEngine.current
    val actions = LocalActions.current
    val dim = Ink.PlayerText.copy(alpha = 0.81f)
    Row(
        modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        GlyphBtn(state.playOrder.icon(), dim, iconSize = 20.dp, width = 44.dp, height = 48.dp) { engine.cyclePlayOrder() }
        GlyphBtn(MuseaIcons.Prev, Ink.PlayerText, iconSize = 27.dp, width = 48.dp, height = 56.dp, enabled = state.now.hasPrevious) { engine.previous() }
        Box(
            Modifier
                .size(roundSize)
                .shadow(6.dp, CircleShape, ambientColor = Color(0x26100B09), spotColor = Color(0x26100B09))
                .clip(CircleShape)
                .background(Ink.RoundBg)
                .plainClickable { engine.togglePlayPause() },
            contentAlignment = Alignment.Center,
        ) {
            Crossfade(if (state.playWhenReady) MuseaIcons.Pause else MuseaIcons.Play, animationSpec = tween(140), label = "toggle") { icon ->
                val scale = if (icon == MuseaIcons.Pause) 0.37f else 0.41f
                Icon(icon, "播放或暂停", tint = Ink.RoundFg, modifier = Modifier.size(roundSize * scale))
            }
        }
        GlyphBtn(MuseaIcons.Next, Ink.PlayerText, iconSize = 27.dp, width = 48.dp, height = 56.dp, enabled = state.now.hasNext) { engine.next() }
        GlyphBtn(MuseaIcons.Queue, dim, iconSize = 22.dp, width = 44.dp, height = 48.dp) { actions.openSheet(Sheet.Queue) }
    }
}

/** 字幕模式：顶部一行紧凑的曲目信息，下面是跟着播放高亮的字幕。 */
@Composable
private fun LyricsPane(track: TrackInfo, favorite: Boolean, captions: Lyrics, active: Int, onLogin: () -> Unit, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth().padding(top = 8.dp, start = 27.dp, end = 23.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Cover(track.cover, Modifier.size(60.dp), shape = RoundedCornerShape(14.dp))
            Column(Modifier.weight(1f).padding(start = 14.dp)) {
                Text(track.name, style = textStyle(18, 650, 1.3f, spacing = -0.25f, color = Ink.PlayerText), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    track.upLine,
                    style = textStyle(12, 400, color = Ink.PlayerText.copy(alpha = 0.66f)),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(top = 4.dp),
                )
            }
            val actions = LocalActions.current
            HeartAndComment(favorite, onComment = { actions.openSheet(Sheet.Comments(track.bvid)) })
        }
        Text(
            captions.label.ifEmpty { "歌词" },
            style = textStyle(10, 400, spacing = 1f, color = Ink.PlayerText.copy(alpha = 0.6f)),
            modifier = Modifier.padding(start = 28.dp, top = 8.dp, bottom = 8.dp),
        )
        Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
            TimedLines(captions, active, onLogin)
        }
    }
}

private fun PlayOrder.icon(): ImageVector = when (this) {
    PlayOrder.SEQUENTIAL -> MuseaIcons.Order
    PlayOrder.REPEAT_ALL -> MuseaIcons.Repeat
    PlayOrder.REPEAT_ONE -> MuseaIcons.One
    PlayOrder.SHUFFLE -> MuseaIcons.Shuffle
}

/** 进度用的写法，0 也显示成 0:00（和列表里的时长不同）。 */
private fun clock(seconds: Long): String {
    val s = seconds.coerceAtLeast(0)
    val h = s / 3600
    return if (h > 0) "%d:%02d:%02d".format(h, s / 60 % 60, s % 60) else "%d:%02d".format(s / 60, s % 60)
}
