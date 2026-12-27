package app.musea.player.core

import musea.core.MuseaException
import musea.core.PlayState
import musea.core.PlayOrder
import musea.core.QueueItem
import musea.core.SearchItem
import musea.core.Track
import musea.core.VideoParts

// UniFFI 的错误在 Kotlin 侧按变体分类；给用户看的是 detail。
fun Exception.userText(): String = when (this) {
    is MuseaException.InvalidInput -> detail
    is MuseaException.Platform -> detail
    is MuseaException.NoData -> detail
    is MuseaException.NoAudio -> detail
    is MuseaException.NoVideo -> detail
    is MuseaException.NoPart -> detail
    is MuseaException.Network -> detail
    is MuseaException.Storage -> detail
    is MuseaException.Internal -> detail
    is MuseaException.ProviderDisabled -> detail
    is MuseaException.LoginRequired -> detail
    is MuseaException.LoginExpired -> detail
    is MuseaException.PermissionDenied -> detail
    is MuseaException.PreviewOnly -> detail
    is MuseaException.Unsupported -> detail
    else -> message ?: javaClass.simpleName
}

private val SERIES = Regex("^【([^】]+)】(?=.)")
private val LEAD_SPLIT = Regex("\\s+[|｜/]\\s+|｜|——")

/** 去掉标题开头的【栏目】前缀。 */
fun seriesOf(title: String): String = SERIES.find(title)?.groupValues?.get(1).orEmpty()

fun String.withoutSeries(): String {
    val series = SERIES.find(this) ?: return this
    return removePrefix(series.value).trim()
}

/** 主推卡上的标题：取「|」之前的主标题；太短就用完整标题。 */
fun String.headline(): String {
    val lead = LEAD_SPLIT.split(this).first()
    return if (lead.length > 5) lead else this
}

fun String.partUrl(part: Int? = null): String =
    if (part == null) "https://www.bilibili.com/video/$this" else "https://www.bilibili.com/video/$this?p=$part"

/** 搜索/推荐里的一个视频。 */
data class Video(
    val bvid: String,
    val rawTitle: String,
    val up: String,
    val cover: String,
    /** B 站给的格式化时长（"2:42:02"），可能为空。 */
    val duration: String,
) {
    val series: String = seriesOf(rawTitle)
    val title: String = rawTitle.withoutSeries()
    val headline: String = title.headline()
    val upLine: String = "UP · $up"
}

/** B 站接口给的图片地址有的是 http，而应用只放行 https（网络配置里只有回环代理能用 http），统一升级。 */
fun String.httpsCover(): String = if (startsWith("http://", ignoreCase = true)) "https://" + substring(7) else this

fun SearchItem.toVideo(): Video {
    require(provider == "bilibili")
    return Video(id, title, author, cover.httpsCover(), duration)
}

fun SearchItem.toTrack(): Track {
    require(provider != "bilibili" && key == "$provider:$id")
    return Track(provider, id, title, author, cover.httpsCover(), null, null)
}

val SearchItem.isVideo get() = kind.toInt() == 4
fun providerName(id: String) = when (id) {
    "bilibili" -> "哔哩哔哩"
    "qqmusic" -> "QQ 音乐"
    "netease" -> "网易云音乐"
    else -> id
}

fun List<SearchItem>.distinctVideos(): List<Video> =
    filter { it.provider == "bilibili" }.map { it.toVideo() }.distinctBy { it.bvid }

/** 队列里的一首：一次入队一个条目。 */
data class TrackInfo(
    val entryId: Long?,
    val bvid: String,
    val cid: Long,
    val cover: String,
    val up: String,
    val videoTitle: String,
    /** 多分 P 时的分 P 名；单 P 视频为 null。 */
    val partTitle: String?,
    val key: String,
) {
    val provider get() = key.substringBefore(':')
    val isMv get() = key.substringAfter(':').startsWith("mv:")
    val series: String = seriesOf(videoTitle)
    /** 播放页的大标题：有分 P 名用分 P 名，否则是去掉栏目前缀的视频标题。 */
    val name: String = if (bvid.isEmpty()) videoTitle else partTitle ?: videoTitle.withoutSeries()
    val isPart: Boolean = partTitle != null

    val upLine: String get() = if (bvid.isNotEmpty()) "UP · $up" else "${providerName(provider)} · $up"
}

val Track.key: String get() = "$provider:$sourceId"

fun Track.toInfo(): TrackInfo {
    val bili = provider == "bilibili"
    val bvid = if (bili) sourceId.substringBefore(':') else ""
    val cid = if (bili) sourceId.substringAfter(':').toLongOrNull() ?: 0L else 0L
    val videoTitle = album.takeIf { bili }
    val video = videoTitle ?: title
    val part = if (videoTitle != null && title.length > video.length + 3 && title.startsWith("$video · ")) {
        title.substring(video.length + 3)
    } else {
        null
    }
    return TrackInfo(null, bvid, cid, cover.httpsCover(), artist, video, part, key)
}

data class QueueEntry(val entryId: Long, val track: TrackInfo) {
    val key: Long get() = entryId
}

fun QueueItem.toEntry(): QueueEntry = QueueEntry(entryId, track.toInfo())

/** 选集抽屉里的一个分 P。 */
data class Part(val index: Int, val cid: Long, val name: String, val durationSecs: Int)

data class Episode(val title: String, val up: String, val cover: String, val parts: List<Part>) {
    val multiple: Boolean get() = parts.size > 1
}

fun VideoParts.toEpisode(): Episode = Episode(title, artist, cover.httpsCover(), parts.mapIndexed { i, p -> Part(i + 1, p.cid, p.name, p.durationSecs) })

data class ArtistInfo(val name: String, val tag: String)

data class PlaylistInfo(val id: Long, val name: String, val count: Long)

val PlayState.isBusy: Boolean get() = this == PlayState.LOADING

val PlayOrder.next: PlayOrder
    get() = when (this) {
        PlayOrder.SEQUENTIAL -> PlayOrder.REPEAT_ALL
        PlayOrder.REPEAT_ALL -> PlayOrder.REPEAT_ONE
        PlayOrder.REPEAT_ONE -> PlayOrder.SHUFFLE
        PlayOrder.SHUFFLE -> PlayOrder.SEQUENTIAL
    }

val PlayOrder.label: String
    get() = when (this) {
        PlayOrder.SEQUENTIAL -> "顺序播放"
        PlayOrder.REPEAT_ALL -> "列表循环"
        PlayOrder.REPEAT_ONE -> "单曲循环"
        PlayOrder.SHUFFLE -> "随机播放"
    }
