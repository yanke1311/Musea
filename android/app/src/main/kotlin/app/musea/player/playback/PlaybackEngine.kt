package app.musea.player.playback

import android.app.Application
import android.content.Intent
import android.os.Looper
import android.util.Log
import androidx.core.net.toUri
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import app.musea.player.core.Episode
import app.musea.player.core.MuseaCore
import app.musea.player.core.key
import app.musea.player.core.toTrack
import app.musea.player.core.next
import app.musea.player.core.QueueEntry
import app.musea.player.core.TrackInfo
import app.musea.player.core.toEntry
import app.musea.player.core.toEpisode
import app.musea.player.core.toInfo
import app.musea.player.core.userText
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import musea.core.PlayOrder
import musea.core.PlayState
import musea.core.Playback
import musea.core.PlayerLibrary
import musea.core.QueueSnapshot
import musea.core.Track
import musea.core.VideoParts

data class NowPlaying(
    val state: PlayState = PlayState.IDLE,
    val session: Long = 0,
    val track: TrackInfo? = null,
    val hasNext: Boolean = false,
    val hasPrevious: Boolean = false,
    val favorite: Boolean = false,
    val partIndex: Int? = null,
    val partCount: Int? = null,
)

internal fun NowPlaying.updated(playback: Playback): NowPlaying {
    val raw = playback.track?.toInfo()
    val same = raw != null && track?.key == raw.key
    return NowPlaying(
        state = playback.state,
        session = playback.session,
        track = (if (same) track else raw)?.copy(entryId = playback.entryId),
        hasNext = playback.hasNext,
        hasPrevious = playback.hasPrevious,
        favorite = same && favorite,
        partIndex = if (same) partIndex else null,
        partCount = if (same) partCount else null,
    )
}

data class Progress(val positionMs: Long = 0, val durationMs: Long = 0)

data class PlayerUiState(
    val duplicates: Long = 0,
    val startupError: String? = null,
    val now: NowPlaying = NowPlaying(),
    val isPlaying: Boolean = false,
    val playWhenReady: Boolean = false,
    val playOrder: PlayOrder = PlayOrder.SEQUENTIAL,
    /** 睡眠定时剩余的分钟数档位；0 表示关闭。 */
    val sleepMinutes: Int = 0,
    val queue: List<QueueEntry> = emptyList(),
    val message: String = "",
    /** 每条新提示加一，界面据此显示后自动消失。 */
    val messageTick: Int = 0,
)

/**
 * 把 Rust core 和 ExoPlayer 接起来。流程和桌面端的 RustWorker + Controller 一致：
 * core 是唯一的推进者，播放器只负责按回执放音、把播放事件回报回去。
 *
 * 队列由 Rust 管，这里的 ExoPlayer 永远只有当前一首。上一首/下一首的判断在 Rust，
 * 所以通知栏和耳机按键拿到的是 [sessionPlayer]：它把切歌转交给 core。
 * 所有方法都只能在主线程调用。
 */
@androidx.annotation.OptIn(androidx.media3.common.util.UnstableApi::class)
class PlaybackEngine private constructor(private val app: Application) {
    val state = kotlinx.coroutines.flow.MutableStateFlow(PlayerUiState())

    val progress = kotlinx.coroutines.flow.MutableStateFlow(Progress())

    private val player: ExoPlayer = ExoPlayer.Builder(app)
        .setAudioAttributes(
            AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(),
            /* handleAudioFocus = */ true,
        )
        .setHandleAudioBecomingNoisy(true)
        .build()

    private val mainScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    /** 分 P 信息的缓存，键是 bvid。 */
    private val episodes = android.util.LruCache<String, VideoParts>(48)

    /** 当前交给播放器的会话号；0 表示没有在播。过期会话的播放器事件一律丢弃。 */
    private var session = 0L
    private var pendingResumeMs = 0L
    private var readyReported = false
    private var ticker: Job? = null

    /** core 给出的当前曲目原样保留，收藏时要原样传回去。 */
    private var current: Track? = null

    /** 通知栏和系统媒体控制用的播放器。 */
    val sessionPlayer: Player = object : ForwardingPlayer(player) {
        override fun seekToNext() = next()

        override fun seekToPrevious() = previous()

        override fun getAvailableCommands(): Player.Commands {
            // 队列在 Rust 里，播放器自己不知道有没有上一首/下一首，这里替它回答。
            val commands = super.getAvailableCommands().buildUpon()
                .remove(Player.COMMAND_SEEK_TO_NEXT)
                .remove(Player.COMMAND_SEEK_TO_PREVIOUS)
            if (state.value.now.hasNext) commands.add(Player.COMMAND_SEEK_TO_NEXT)
            if (state.value.now.hasPrevious) commands.add(Player.COMMAND_SEEK_TO_PREVIOUS)
            return commands.build()
        }

        override fun isCommandAvailable(command: Int): Boolean = getAvailableCommands().contains(command)

        override fun hasNextMediaItem(): Boolean = state.value.now.hasNext

        override fun hasPreviousMediaItem(): Boolean = state.value.now.hasPrevious
    }

    // ---------- 对外命令 ----------

    /** 把输入（BV 号或视频链接）入队并从第一项开始播。 */
    fun playTracks(rows: List<musea.core.SearchItem>) = playAndOpen { lib ->
        lib.playTracks(rows.map { it.toTrack() })
    }

    fun appendTrack(row: musea.core.SearchItem) = launch {
        publishQueue(MuseaCore.library { it.enqueueCatalog(row.toTrack()) })
    }

    fun playVideo(input: String) = playAndOpen { it.playVideo(input) }

    val opened = kotlinx.coroutines.flow.MutableSharedFlow<Long>(extraBufferCapacity = 1)

    private fun playAndOpen(block: (PlayerLibrary) -> musea.core.QueuePlayback) = launch {
        ensureService()
        val result = MuseaCore.library(block)
        publishQueue(result.snapshot)
        applyPlayback(result.playback)
        result.playback.entryId?.let { opened.emit(it) }
    }

    fun playRecent(key: String) = playAndOpen { it.playRecent(key) }

    fun enableProvider(id: String, enabled: Boolean) = launch {
        val playing = session
        val position = audioPosition()
        MuseaCore.library {
            if (!enabled && playing != 0L && current?.provider == id && readyReported) it.setProgress(playing, position)
            it.setProviderEnabled(id, enabled)
        }
        if (enabled) MuseaCore.restoreAccount(id) else MuseaCore.syncSources()
    }

    fun setPlayableOnly(enabled: Boolean) = launch {
        MuseaCore.library { it.setPlayableOnly(enabled) }
        MuseaCore.playableOnly.value = enabled
    }

    fun setCuratedMode(mode: String) = launch {
        MuseaCore.library { it.setCuratedMode(mode) }
        MuseaCore.curatedMode.value = mode
    }

    fun playEntry(entryId: Long) = command { it.play(entryId) }

    fun next() = command { it.next() }

    fun previous() = command { it.previous() }

    fun retry() = command { it.retry() }

    fun playFavorites(all: Boolean, key: String = "", source: String = "") = playAndOpen {
        if (all) it.playFavoritesFrom(source) else it.playFavorite(key)
    }

    fun appendAll(bvid: String) = launch {
        publishQueue(MuseaCore.library { it.enqueueVideo(bvid).snapshot })
    }

    fun deduplicate() = launch { publishQueue(MuseaCore.library { it.removeDuplicates() }) }

    fun togglePlayPause() {
        if (player.playbackState == Player.STATE_IDLE) retry() else player.playWhenReady = !player.playWhenReady
    }

    fun audioPosition(): Long = player.currentPosition.coerceAtLeast(0)

    fun seekTo(positionMs: Long) {
        val s = session
        if (s == 0L) return
        val position = positionMs.coerceAtLeast(0)
        player.seekTo(position)
        publishProgress()
        launch { MuseaCore.library { it.setProgress(s, position) } }
    }

    fun setPlayOrder(order: PlayOrder) = launch {
        publishQueue(MuseaCore.library { it.setPlayOrder(order); it.queueSnapshot() })
        state.value = state.value.copy(playOrder = order)
    }

    fun cyclePlayOrder() = setPlayOrder(state.value.playOrder.next)

    fun refreshLiked(key: String, liked: Boolean) {
        MuseaCore.favoriteChanged(key, liked)
        if (current?.key == key) state.value = state.value.copy(now = state.value.now.copy(favorite = liked))
    }

    fun toggleFavorite() {
        val track = current ?: return
        val target = state.value.now.favorite
        launch {
            MuseaCore.library { if (target) it.removeFavorite(track.key) else it.addFavorite(track) }
            refreshLiked(track.key, !target)
        }
    }

    /** 把单个分 P 或链接加到队列末尾，不打断当前播放。 */
    fun append(input: String) = launch {
        publishQueue(MuseaCore.library { it.open(input) })
    }

    fun removeEntry(entryId: Long) = launch {
        val (snapshot, playback) = MuseaCore.library { it.remove(entryId) to it.playback() }
        publishQueue(snapshot)
        applyPlayback(playback)
    }

    /** 把歌单加入队列末尾，不打断当前播放。 */
    fun loadPlaylist(id: Long) = launch {
        publishQueue(MuseaCore.library { it.loadPlaylist(id) })
    }

    private var sleepJob: Job? = null

    /** 睡眠定时：到点后暂停。0 表示关闭。 */
    fun setSleepTimer(minutes: Int) {
        sleepJob?.cancel()
        sleepJob = null
        state.value = state.value.copy(sleepMinutes = minutes)
        if (minutes > 0) {
            sleepJob = mainScope.launch {
                delay(minutes * 60_000L)
                player.playWhenReady = false
                state.value = state.value.copy(sleepMinutes = 0)
            }
        }
    }

    /** 查询一个视频的全部分 P（带缓存）。会访问网络。 */
    suspend fun episode(bvid: String): Episode =
        episodes[bvid]?.toEpisode() ?: MuseaCore.library { it.videoParts(bvid) }.also { episodes.put(bvid, it) }.toEpisode()

    // ---------- 回执与播放器事件 ----------

    private fun command(block: suspend (PlayerLibrary) -> Playback?) {
        launch {
            ensureService()
            val playback = MuseaCore.library(block)
            if (playback != null) applyPlayback(playback)
        }
    }

    private fun report(s: Long, block: (PlayerLibrary) -> Playback) {
        launch { if (session == s) applyPlayback(MuseaCore.library(block)) }
    }

    private fun launch(block: suspend () -> Unit) = mainScope.launch {
        runCatching { block() }.onFailure { error ->
            if (error is kotlinx.coroutines.CancellationException) throw error
            if (error is musea.core.MuseaException.LoginExpired) MuseaCore.syncSources()
            Log.e(TAG, "core command failed: ${error.javaClass.simpleName}")
            val text = (error as? Exception)?.userText() ?: error.message ?: error.javaClass.simpleName
            state.value = state.value.copy(message = text, messageTick = state.value.messageTick + 1)
        }
    }

    private fun ensureService() {
        app.startService(Intent(app, PlaybackService::class.java))
    }

    private val listener = object : Player.Listener {
        override fun onPlaybackStateChanged(playbackState: Int) {
            val s = session
            if (s == 0L) return
            when (playbackState) {
                Player.STATE_READY -> if (!readyReported) {
                    readyReported = true
                    if (pendingResumeMs > 0) {
                        player.seekTo(pendingResumeMs)
                        pendingResumeMs = 0
                    }
                    report(s) { it.reportReady(s) }
                }
                // 播完：由 core 决定切下一首（返回新的 loading 会话）还是停下。
                Player.STATE_ENDED -> report(s) { it.reportEnded(s) }
            }
            publishProgress()
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            state.value = state.value.copy(isPlaying = isPlaying)
            if (isPlaying) startTicker() else {
                ticker?.cancel()
                val s = session
                val position = player.currentPosition
                if (s != 0L && position >= 0 && player.playbackState == Player.STATE_READY)
                    this@PlaybackEngine.launch { MuseaCore.library { it.setProgress(s, position) } }
            }
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            state.value = state.value.copy(playWhenReady = playWhenReady, isPlaying = player.isPlaying)
            val s = session
            if (s == 0L) return
            when (reason) {
                Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST,
                Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_FOCUS_LOSS,
                Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_BECOMING_NOISY,
                Player.PLAY_WHEN_READY_CHANGE_REASON_REMOTE,
                -> report(s) { it.reportPause(s, !playWhenReady) }
            }
        }

        override fun onPlayerError(error: PlaybackException) {
            val s = session
            Log.e(TAG, "player error ${error.errorCodeName}")
            if (s != 0L) report(s) { it.reportFailed(s, error.errorCodeName) }
        }
    }

    init {
        check(Looper.myLooper() == Looper.getMainLooper()) { "PlaybackEngine 必须在主线程创建" }
        player.addListener(listener)
        mainScope.launch {
            MuseaCore.active.collect { active ->
                if ("bilibili" !in active) episodes.evictAll()
                restore()
            }
        }
    }

    fun restore() = launch {
        val (order, queue, playback) = try {
            MuseaCore.library { Triple(it.playOrder(), it.queueSnapshot(), it.playback()) }
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            state.value = state.value.copy(startupError = e.userText())
            return@launch
        }
        state.value = state.value.copy(startupError = null)
        state.value = state.value.copy(playOrder = order)
        publishQueue(queue)
        applyPlayback(playback)
    }

    /** 应用 core 的回执（对应桌面端 Controller::applyPlayback）。 */
    private fun applyPlayback(playback: Playback) {
        if (playback.queueChanged) refreshQueue()
        when (playback.state) {
            // 只有 loading 带 source；拿到新地址就交给播放器，Rust 负责让旧地址立刻失效。
            PlayState.LOADING -> if (playback.source.isNotEmpty() && playback.session != session) install(playback)
            // 队尾停止或当前条目被移除：core 显式要求停。
            PlayState.FAILED, PlayState.IDLE -> if (session != 0L) stopPlayer()
            else -> Unit
        }
        val before = state.value.now
        val now = before.updated(playback)
        current = playback.track
        state.value = state.value.copy(
            now = now,
            message = if (playback.state == PlayState.FAILED) playback.message else state.value.message,
            messageTick = if (playback.state == PlayState.FAILED) state.value.messageTick + 1 else state.value.messageTick,
        )
        val info = now.track
        if (info != null && before.track?.key != info.key) {
            refreshFavorite(info)
            refreshPartPosition(info)
        }
        publishProgress()
    }

    private fun install(playback: Playback) {
        session = playback.session
        pendingResumeMs = playback.resumeMs
        readyReported = false
        val info = playback.track?.toInfo()
        val metadata = MediaMetadata.Builder()
            .setTitle(info?.name.orEmpty())
            .setArtist(info?.upLine.orEmpty())
            .setArtworkUri(info?.cover?.takeIf { it.isNotBlank() }?.toUri())
            .build()
        player.setMediaItem(MediaItem.Builder().setUri(playback.source).setMediaMetadata(metadata).build())
        player.prepare()
        player.playWhenReady = true
    }

    private fun stopPlayer() {
        session = 0L
        ticker?.cancel()
        player.playWhenReady = false
        player.stop()
        player.clearMediaItems()
    }

    private fun refreshQueue() = launch { publishQueue(MuseaCore.library { it.queueSnapshot() }) }

    private fun publishQueue(snapshot: QueueSnapshot) {
        val before = state.value
        state.value = before.copy(
            duplicates = snapshot.duplicateCount,
            queue = snapshot.queue.map { it.toEntry() },
            now = before.now.copy(hasNext = snapshot.hasNext, hasPrevious = snapshot.hasPrevious),
        )
    }

    private fun refreshFavorite(info: TrackInfo) = launch {
        val favorite = MuseaCore.library { it.isFavorite(info.key) }
        if (state.value.now.track?.key == info.key) {
            state.value = state.value.copy(now = state.value.now.copy(favorite = favorite))
        }
    }

    private fun refreshPartPosition(info: TrackInfo) = launch {
        if (info.bvid.isEmpty()) return@launch
        val episode = runCatching { episode(info.bvid) }.getOrNull() ?: return@launch
        val index = episode.parts.indexOfFirst { it.cid == info.cid }
        if (state.value.now.track?.key == info.key) {
            state.value = state.value.copy(
                now = state.value.now.copy(
                    track = if (episode.multiple && index >= 0) state.value.now.track?.copy(
                        videoTitle = episode.title, partTitle = episode.parts[index].name,
                    ) else state.value.now.track,
                    partIndex = if (index >= 0 && episode.multiple) index + 1 else null,
                    partCount = episode.parts.size,
                ),
            )
        }
    }

    /** 每 0.5 秒同步一次进度；每 5 秒向 core 回报一次，和桌面端一致。 */
    private fun startTicker() {
        ticker?.cancel()
        ticker = mainScope.launch {
            var tick = 0
            while (isActive) {
                delay(500)
                val s = session
                if (s == 0L) continue
                publishProgress()
                if (++tick % 10 == 0) {
                    val position = player.currentPosition.coerceAtLeast(0)
                    this@PlaybackEngine.launch { MuseaCore.library { it.setProgress(s, position) } }
                }
            }
        }
    }

    private fun publishProgress() {
        val duration = player.duration
        progress.value = Progress(audioPosition(), if (duration == C.TIME_UNSET) 0 else duration.coerceAtLeast(0))
    }

    companion object {
        private const val TAG = "Musea"

        @Volatile
        private var instance: PlaybackEngine? = null

        fun get(app: Application): PlaybackEngine = instance ?: synchronized(this) {
            instance ?: PlaybackEngine(app).also { instance = it }
        }
    }
}
