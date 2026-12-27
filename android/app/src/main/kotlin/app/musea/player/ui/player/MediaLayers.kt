package app.musea.player.ui.player

import android.view.TextureView
import android.os.SystemClock
import android.util.Log
import app.musea.player.BuildConfig
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.PlaybackException
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector
import app.musea.player.core.MuseaCore
import app.musea.player.core.TrackInfo
import app.musea.player.core.userText
import app.musea.player.ui.*
import app.musea.player.ui.components.*
import app.musea.player.ui.theme.MuseaIcons
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import musea.core.Caption
import kotlin.math.abs

internal fun List<Caption>.activeAt(time: Long): Int {
    val index = binarySearchBy(time) { it.ms }.let { if (it >= 0) it else -it - 2 }
    val line = getOrNull(index) ?: return -1
    return if (line.endMs <= line.ms || time < line.endMs) index else -1
}

internal data class Lyrics(
    val lines: List<Caption> = emptyList(),
    val message: String = "正在读取字幕…",
    val login: Boolean = false,
    val label: String = "AI 字幕",
    val failed: Boolean = false,
)

@Composable
internal fun rememberLyrics(track: TrackInfo, retry: Int): Lyrics {
    val account by MuseaCore.account.collectAsState()
    if (track.isMv) return Lyrics(message = "", label = "")
    val bili = track.bvid.isNotBlank()
    if (bili && !LocalPrefs.current.subtitles) return Lyrics(message = "B 站字幕已关闭")
    return key(track.key, account, retry) {
        val value by produceState(if(bili) Lyrics() else Lyrics(message = "正在读取歌词…", label = "")) {
            value = try {
                val data = if (bili) MuseaCore.captions(track.bvid, track.cid) else MuseaCore.catalog { it.musicLyrics(track.key) }
                if (bili) {
                    Lyrics(data.lines, if (data.needsLogin) "登录后查看字幕" else "此分 P 暂无字幕", data.needsLogin,
                        label = if (data.language.isBlank() || data.language.startsWith("ai-")) "AI 字幕" else "CC 字幕")
                } else {
                    Lyrics(data.lines, "当前版本暂无同步歌词", label = "")
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Lyrics(message = e.userText(), failed = true, label = if (bili) "字幕" else "歌词")
            }
        }
        value
    }
}

@Composable
internal fun TimedLines(lyrics: Lyrics, active: Int, action: () -> Unit) {
    val engine = LocalEngine.current
    val prefs = LocalPrefs.current
    val list = rememberLazyListState()
    if (lyrics.lines.isEmpty()) {
        val label = when { lyrics.login -> "去登录"; lyrics.failed -> "重试"; else -> null }
        StateCard(MuseaIcons.Lyric, lyrics.message, "", label, action, dark = true)
        return
    }
    val style = textStyle(prefs.lyricSize, 800, 1.48f, spacing = 0.1f, color = Color.White)
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val inset = (maxHeight / 2 - 28.dp).coerceAtLeast(0.dp)
        LaunchedEffect(active, lyrics, inset) {
            if (active >= 0 && !list.isScrollInProgress) {
                if (prefs.reduceMotion) list.scrollToItem(active)
                else list.animateScrollToItem(active)
            }
        }
        LazyColumn(
            modifier = Modifier.fillMaxSize()
                .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                .drawWithCache {
                    val mask = Brush.verticalGradient(
                        0f to Color.Transparent, 0.14f to Color.Black,
                        0.84f to Color.Black, 1f to Color.Transparent,
                    )
                    onDrawWithContent {
                        drawContent()
                        drawRect(mask, blendMode = BlendMode.DstIn)
                    }
                },
            state = list,
            contentPadding = PaddingValues(start = 28.dp, end = 40.dp, top = inset, bottom = inset),
        ) {
            items(lyrics.lines.size) { i ->
                val line = lyrics.lines[i]
                val emphasis by animateFloatAsState(
                    if (active == i) 1f else 0f, tween(if (prefs.reduceMotion) 0 else 280),
                    label = "lyricEmphasis",
                )
                Text(if (prefs.translations && !line.translation.isNullOrBlank()) line.text + "\n" + line.translation else line.text, style = style, modifier = Modifier.padding(vertical = 10.dp)
                    .graphicsLayer {
                        transformOrigin = TransformOrigin(0f, 0.5f)
                        scaleX = 1f + emphasis * 0.07f
                        scaleY = scaleX
                        alpha = 0.43f + emphasis * 0.57f
                    }
                    .plainClickable { engine.seekTo(line.ms + (prefs.lyricOffset * 1000).toLong()) })
            }
        }
    }
}

/** MV 的原声和画面由同一个主播放器解码，收起播放页只释放画面输出。 */
@Composable
internal fun EmbeddedVideo(trackKey: String) {
    val player = LocalEngine.current.sessionPlayer
    val context = LocalContext.current
    val view = remember(trackKey) { TextureView(context) }
    val lifecycle = androidx.lifecycle.compose.LocalLifecycleOwner.current
    var ratio by remember(trackKey) { mutableFloatStateOf(16f / 9) }
    DisposableEffect(view, lifecycle, player) {
        val listener = object : Player.Listener {
            override fun onVideoSizeChanged(size: androidx.media3.common.VideoSize) {
                if (size.width > 0 && size.height > 0) ratio = size.width * size.pixelWidthHeightRatio / size.height
            }
        }
        val observer = androidx.lifecycle.LifecycleEventObserver { _, event ->
            when (event) {
                androidx.lifecycle.Lifecycle.Event.ON_START -> player.setVideoTextureView(view)
                androidx.lifecycle.Lifecycle.Event.ON_STOP -> player.clearVideoTextureView(view)
                else -> Unit
            }
        }
        listener.onVideoSizeChanged(player.videoSize)
        player.addListener(listener)
        lifecycle.lifecycle.addObserver(observer)
        onDispose {
            lifecycle.lifecycle.removeObserver(observer)
            player.removeListener(listener)
            player.clearVideoTextureView(view)
        }
    }
    Box(Modifier.fillMaxSize(),contentAlignment=Alignment.Center) {
        AndroidView(factory = { view }, modifier = Modifier.aspectRatio(ratio))
    }
}

// Video is muted. Only the audio player owns focus, transport and the playback clock.
@androidx.annotation.OptIn(androidx.media3.common.util.UnstableApi::class)
@Composable
internal fun Preview(track: TrackInfo, close: () -> Unit) {
    val context = LocalContext.current
    val engine = LocalEngine.current
    val actions = LocalActions.current
    val started = remember(track.bvid, track.cid) { SystemClock.elapsedRealtime() }
    val video = remember(track.bvid, track.cid) {
        val renderers = DefaultRenderersFactory(context).setEnableDecoderFallback(true)
            .setMediaCodecSelector { mimeType, secure, tunneling ->
                // Goldfish may initialize successfully then fail on its first input buffer.
                MediaCodecSelector.DEFAULT.getDecoderInfos(mimeType, secure, tunneling)
                    .sortedBy { it.name == "c2.goldfish.h264.decoder" }
            }
        // Switch to the next validated CDN on a gateway failure instead of retrying a dead node.
        val policy = object : DefaultLoadErrorHandlingPolicy() {
            override fun getRetryDelayMsFor(info: androidx.media3.exoplayer.upstream.LoadErrorHandlingPolicy.LoadErrorInfo): Long {
                val code = (info.exception as? androidx.media3.datasource.HttpDataSource.InvalidResponseCodeException)?.responseCode
                return if (code == 502) C.TIME_UNSET else super.getRetryDelayMsFor(info)
            }
        }
        val sources = DefaultMediaSourceFactory(context).setLoadErrorHandlingPolicy(policy)
        ExoPlayer.Builder(context, renderers).setMediaSourceFactory(sources).build().apply {
            volume = 0f
            trackSelectionParameters = trackSelectionParameters.buildUpon()
                .setTrackTypeDisabled(C.TRACK_TYPE_AUDIO, true).build()
        }
    }
    var restarted by remember(video) { mutableStateOf(false) }
    var failed by remember(video) { mutableStateOf(false) }
    var ready by remember(video) { mutableStateOf(false) }
    var ratio by remember(video) { mutableFloatStateOf(16f / 9f) }
    DisposableEffect(video) {
        video.addListener(object : Player.Listener {
            override fun onRenderedFirstFrame() {
                if (!ready && BuildConfig.DEBUG) Log.d("MuseaPreview", "firstFrameMs=${SystemClock.elapsedRealtime() - started}")
                ready = true
            }
            override fun onVideoSizeChanged(size: androidx.media3.common.VideoSize) {
                if (size.height > 0 && size.width > 0) ratio = size.width * size.pixelWidthHeightRatio / size.height
            }
            override fun onPlayerError(error: PlaybackException) {
                // Reopen a fragmented track once if the parser loses state after a long seek.
                val item = video.currentMediaItem
                if (ready && !restarted && item != null && error.cause is androidx.media3.common.ParserException) {
                    restarted = true
                    ready = false
                    video.setMediaItem(item, engine.audioPosition())
                    video.prepare()
                } else {
                    failed = true
                }
            }
        })
        onDispose { video.release() }
    }
    LaunchedEffect(video) {
        try {
            val candidates = try {
                MuseaCore.search { it.dashPreview(track.bvid, track.cid) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                emptyList()
            }
            // Ask for the muxed MP4 only after the video-only CDN candidates fail.
            for (i in 0..candidates.size) {
                val source = candidates.getOrNull(i) ?: MuseaCore.search { it.previewSource(track.bvid, track.cid) }
                val uri = MuseaCore.library { it.publishPreview(track.bvid, track.cid, source) }
                failed = false
                ready = false
                video.setMediaItem(MediaItem.fromUri(uri), engine.audioPosition())
                video.prepare()
                var sampleAt: Long? = null
                var sampled = false
                while (!failed) {
                    val position = engine.audioPosition()
                    val drift = abs(video.currentPosition - position)
                    if (video.playbackState == Player.STATE_READY && drift > 280) {
                        video.seekTo(position)
                        sampled = false
                        sampleAt = null
                    } else if (BuildConfig.DEBUG && !sampled && ready && video.playbackState == Player.STATE_READY) {
                        val now = SystemClock.elapsedRealtime()
                        if (sampleAt == null) sampleAt = now + 1000
                        if (now >= sampleAt) {
                            Log.d("MuseaPreview", "readyDriftMs=$drift")
                            sampled = true
                        }
                    }
                    video.playWhenReady = engine.state.value.isPlaying
                    delay(150)
                }
            }
            actions.toast("原视频暂不可用，继续收听音频")
            close()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            actions.toast("此分 P 暂无可同步视频，继续收听音频")
            close()
        } finally {
            withContext(NonCancellable) { MuseaCore.library { it.clearPreview() } }
        }
    }
    Box(Modifier.fillMaxSize().plainClickable(onClick = close), contentAlignment = Alignment.Center) {
        AndroidView(factory = { TextureView(it).also(video::setVideoTextureView) }, modifier = Modifier.aspectRatio(ratio))
        if (!ready) Text("正在同步原视频…", color = Color.White)
    }
}
