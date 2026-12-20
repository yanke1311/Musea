package app.musea.player.ui.home

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.BiasAlignment
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.musea.player.core.ArtistInfo
import app.musea.player.core.MuseaCore
import app.musea.player.core.Settings
import app.musea.player.core.Video
import app.musea.player.core.distinctVideos
import app.musea.player.core.toVideo
import app.musea.player.ui.LocalActions
import app.musea.player.ui.theme.LocalPalette
import app.musea.player.ui.LocalPlayerState
import app.musea.player.ui.LocalPrefs
import app.musea.player.ui.Sheet
import app.musea.player.ui.components.Avatar
import app.musea.player.ui.components.Cover
import app.musea.player.ui.components.GlyphBtn
import app.musea.player.ui.components.MoreButton
import app.musea.player.ui.components.SectionHeader
import app.musea.player.ui.components.StateCard
import app.musea.player.ui.components.textStyle
import app.musea.player.ui.components.plainClickable
import app.musea.player.ui.components.AlbumCard
import app.musea.player.ui.components.VideoRow
import app.musea.player.ui.components.LocalMainVisible
import app.musea.player.ui.components.AccountAvatar
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import app.musea.player.ui.theme.Ink
import app.musea.player.ui.theme.MuseaIcons
import kotlinx.coroutines.Job
import androidx.lifecycle.compose.LifecycleResumeEffect
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import java.util.Calendar
import kotlinx.coroutines.launch
import musea.core.starterArtists
import musea.core.starterPicks

data class HomeUi(
    val picks: List<Video> = emptyList(),
    /** 当前这一批：第一个是主推，其余进「音乐精选」。刷新不会动它，只有「换一批」才换。 */
    val batch: List<Video> = emptyList(),
    /** 以正在播放或主推为种子查到的相关视频。 */
    val related: List<Video> = emptyList(),
    val relatedSeedTitle: String = "",
    val artists: List<ArtistInfo> = emptyList(),
    val group: Int = 0,
    val failed: Boolean = false,
)

class HomeViewModel : ViewModel() {
    private val _ui = MutableStateFlow(HomeUi())
    val ui: StateFlow<HomeUi> = _ui.asStateFlow()

    private var starter: List<Video> = emptyList()
    private var bundledIds: Set<String> = emptySet()
    /** 最近展示过的 bvid，越靠后越新。 */
    private var recent: List<String> = emptyList()
    private var heroes = emptyList<String>()
    private var lastShown = 0L
    private var leftAt: Long? = null
    private var relatedUpdatedAt: Long? = null
    private var favoriteIds = emptyList<String>()
    private var artistJob: Job? = null
    private var playing: Pair<String, String>? = null
    private var lastPlayed: Pair<String, String>? = null
    private var favorite: Pair<String, String>? = null
    private var initialized = false
    private var replacePlaceholder = true
    private var relatedJob: Job? = null
    private var inFlight: Job? = null
    private var relatedSeed = ""


    init {
        // 先用落盘缓存把页面填上，再联网换成最新推荐。
        viewModelScope.launch {
            starter = runCatching { MuseaCore.call { starterPicks() } }.getOrDefault(emptyList()).map { it.toVideo() }
            bundledIds = starter.map { it.bvid }.toSet()
            val history = Settings.homeHistory()
            recent = history.first
            heroes = history.second
            val picks = HomeFeed.merge(bundledIds, starter, emptyList(), Settings.readHomePicks())
            replacePlaceholder = picks.none { it.bvid !in bundledIds }
            val artists = Settings.readHomeArtists().ifEmpty {
                runCatching { MuseaCore.call { starterArtists() } }.getOrDefault(emptyList()).map { ArtistInfo(it.name, it.tag) }
            }
            val related = Settings.readHomeRelated()
            val relatedSeedTitle = Settings.readHomeRelatedTitle()
            if (related.isNotEmpty()) relatedSeed = Settings.readHomeRelatedSeed()
            val favorites = readFavorites().orEmpty()
            favorite = favorites.lastOrNull()
            favoriteIds = favorites.map { it.first }
            lastPlayed = Settings.lastPlayed()
            _ui.update {
                HomeUi(
                    picks = picks,
                    batch = emptyList(),
                    related = related,
                    relatedSeedTitle = relatedSeedTitle,
                    artists = artists,
                )
            }
            showBatch()
            initialized = true
            refresh()
            updateRelated()
            refreshArtists()
        }
    }

    /** 联网补一批发现。同一时刻只有一个请求在途，失败时保留已有内容。 */
    fun refresh() {
        if (inFlight?.isActive == true) return
        inFlight = viewModelScope.launch {
            val rows = try {
                MuseaCore.search { it.discover("") }
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (_: Exception) {
                null
            }
            val fresh = rows?.distinctVideos().orEmpty()
            if (fresh.isEmpty()) {
                _ui.update { it.copy(failed = true) }
            } else {
                val merged = HomeFeed.merge(bundledIds, starter, fresh, _ui.value.picks)
                _ui.update { state ->
                    state.copy(
                        picks = merged,
                        failed = false,
                    )
                }
                if (replacePlaceholder && merged.any { it.bvid !in bundledIds }) {
                    replacePlaceholder = false
                    showBatch()
                    updateRelated()
                }
                Settings.saveHomePicks(merged)
            }
        }
    }

    private fun showBatch() {
        val state = _ui.value
        val personal = if (relatedSeed == playing?.first || relatedSeed == favorite?.first || relatedSeed == lastPlayed?.first) state.related else emptyList()
        val (batch, history) = HomeFeed.assemble(state.picks, bundledIds, recent, heroes, personal, state.batch)
        if (batch.isEmpty()) return
        _ui.update { it.copy(batch = batch) }
        lastShown = System.currentTimeMillis()
        recent = history.recent
        heroes = history.heroes
        viewModelScope.launch { Settings.saveHomeHistory(history.recent, history.heroes) }
    }

    fun pause() { leftAt = System.currentTimeMillis() }

    fun resume(atTop: Boolean) {
        val left = leftAt
        leftAt = null
        if (!initialized) return
        if (atTop && HomeFeed.shouldRotate(lastShown, left, System.currentTimeMillis())) nextBatch()
        else updateRelated()
    }

    private suspend fun readFavorites() = try {
        MuseaCore.library { library -> library.favorites().map { it.bvid to it.title } }
    } catch (e: kotlinx.coroutines.CancellationException) {
        throw e
    } catch (_: Exception) {
        null
    }

    fun refreshFavorites() {
        if (!initialized) return
        viewModelScope.launch {
            val favorites = readFavorites() ?: return@launch
            val ids = favorites.map { it.first }
            if (ids == favoriteIds) return@launch
            favoriteIds = ids
            favorite = favorites.lastOrNull()
            updateRelated()
            refreshArtists()
        }
    }

    fun nextBatch() {
        replacePlaceholder = false
        showBatch()
        updateRelated()
        if (_ui.value.picks.count { it.bvid !in bundledIds && it.bvid !in recent } < BATCH * 2) refresh()
    }

    fun anotherGroup() = _ui.update { state ->
        val groups = (state.artists.size + 5) / 6
        if (groups == 0) state else state.copy(group = (state.group + 1) % groups)
    }

    /** 播放换了曲目：相关推荐跟着换种子。后发起的查询先回来也不会盖掉新的。 */
    fun onTrackChanged(bvid: String?, title: String) {
        playing = bvid?.takeIf { it.isNotBlank() }?.let { it to title }
        if (initialized) updateRelated()
    }

    private fun updateRelated() {
        val (seed, title) = playing ?: favorite ?: lastPlayed ?: _ui.value.batch.firstOrNull()?.let { it.bvid to it.headline } ?: return
        if (relatedSeed == seed) {
            if (relatedJob?.isActive == true) return
            if (HomeFeed.isFresh(relatedUpdatedAt, System.currentTimeMillis())) return
        } else {
            relatedUpdatedAt = null
            relatedSeed = seed
            _ui.update { it.copy(related = emptyList(), relatedSeedTitle = "") }
        }
        relatedJob?.cancel()
        relatedJob = viewModelScope.launch { loadRelated(seed, title) }
    }

    private suspend fun loadRelated(seed: String, seedTitle: String) {
        val rows = try {
            MuseaCore.search { it.discover(seed) }
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (_: Exception) {
            return
        }
        val videos = rows.distinctVideos().filter { it.bvid != seed }
        if (videos.isEmpty() || seed != relatedSeed) return
        relatedUpdatedAt = System.currentTimeMillis()
        _ui.update { it.copy(related = videos, relatedSeedTitle = seedTitle) }
        Settings.saveHomeRelated(videos, seed, seedTitle)
    }

    /** 艺人：个人来源（最近收藏的 3 个视频）优先，其次音乐区周榜，内置精选垫底。 */
    private fun refreshArtists() {
        artistJob?.cancel()
        artistJob = viewModelScope.launch { loadArtists() }
    }

    private suspend fun loadArtists() {
        val seeds = favoriteIds.filter { it.isNotBlank() }.distinct().takeLast(3)
            .ifEmpty { listOfNotNull(relatedSeed.takeIf { it.isNotBlank() }) }
            .joinToString("\n")
        val found = try {
            MuseaCore.search { it.discoverArtists(seeds) }
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (_: Exception) {
            return
        }
        if (found.isEmpty()) return
        val merged = (found.map { ArtistInfo(it.name, it.tag) } + _ui.value.artists).distinctBy { it.name.lowercase() }.take(48)
        _ui.update { it.copy(artists = merged) }
        Settings.saveHomeArtists(merged)
    }
}

@Composable
fun HomeScreen(vm: HomeViewModel = viewModel()) {
    val ui by vm.ui.collectAsStateWithLifecycle()
    val actions = LocalActions.current
    val player = LocalPlayerState.current
    val visible = LocalMainVisible.current

    val hero = ui.batch.firstOrNull()
    val tiles = ui.batch.drop(1)
    val faces = ui.artists.drop(ui.group * 6).take(6).ifEmpty { ui.artists.take(6) }
    val tail = ui.picks.filterNot { row -> ui.batch.any { it.bvid == row.bvid } }
    val related = ui.related.filterNot { row -> ui.batch.any { it.bvid == row.bvid } }
    val more = related.ifEmpty { tail.take(16) }
    val reduced = LocalPrefs.current.reduceMotion

    // 相关推荐跟着正在播放的曲目走。
    val playing = player.now.track
    androidx.compose.runtime.LaunchedEffect(playing?.bvid) {
        vm.onTrackChanged(playing?.bvid, playing?.videoTitle.orEmpty())
    }
    val list = androidx.compose.foundation.lazy.rememberLazyListState()
    if (visible) androidx.compose.runtime.LaunchedEffect(player.now.favorite) { vm.refreshFavorites() }
    if (visible) LifecycleResumeEffect(vm) {
        vm.resume(!list.canScrollBackward)
        onPauseOrDispose { vm.pause() }
    }

    LazyColumn(
        Modifier.fillMaxSize(),
        state = list,
        contentPadding = PaddingValues(bottom = 16.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        item(key = "header") { HomeHeader() }
        item(key = "greeting") {
            Greeting(count = ui.batch.size, onNext = vm::nextBatch)
        }
        if (hero != null) {
            item(key = "hero") {
                androidx.compose.animation.Crossfade(hero, animationSpec = androidx.compose.animation.core.tween(if (reduced) 0 else 260), label = "hero") { video ->
                    HeroCard(video) { actions.play(video) }
                }
            }
        }
        if (tiles.isNotEmpty()) {
            item(key = "shelf-head") {
                SectionHeader("为你精选", Modifier.padding(horizontal = 20.dp), actionLabel = "全部") { actions.search("") }
            }
            item(key = "shelf") {
                androidx.compose.animation.Crossfade(tiles, animationSpec = androidx.compose.animation.core.tween(if (reduced) 0 else 220), label = "shelf") { rows ->
                    Shelf(rows) { actions.play(it) }
                }
            }
        }
        if (faces.isNotEmpty()) {
            item(key = "people-head") {
                SectionHeader(
                    "发现艺人与 UP 主",
                    Modifier.padding(horizontal = 20.dp),
                    actionLabel = "换一组",
                    actionIcon = MuseaIcons.Repeat,
                    onAction = vm::anotherGroup,
                )
            }
            item(key = "faces") { Faces(faces) { actions.search(it.name) } }
        }
        if (more.isNotEmpty()) {
            item(key = "more-head") {
                SectionHeader(
                    if (related.isNotEmpty()) "相关推荐" else "更多音乐视频",
                    Modifier.padding(horizontal = 20.dp),
                    actionLabel = "搜索",
                ) { actions.search("") }
            }
            if (related.isNotEmpty() && ui.relatedSeedTitle.isNotBlank()) {
                item(key = "more-seed") {
                    Text(
                        "来自「${ui.relatedSeedTitle}」",
                        style = textStyle(12.5f, 400, color = Ink.Sub),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.padding(horizontal = 20.dp).padding(bottom = 2.dp),
                    )
                }
            }
            items(more, key = { "more:${it.bvid}" }) { video ->
                val current = player.now.track?.bvid == video.bvid
                VideoRow(
                    cover = video.cover,
                    title = video.title,
                    subtitle = video.upLine,
                    onClick = { actions.play(video) },
                    active = current,
                    modifier = Modifier.padding(horizontal = 20.dp),
                    trailing = { MoreButton { actions.openSheet(Sheet.Parts(video.bvid)) } },
                )
            }
        }
        // 提示放在最后：有内容可看时只是一行重试，什么都没有时才给整张提示卡。
        if (ui.failed && ui.picks.isEmpty()) {
            item(key = "offline") {
                StateCard(
                    icon = MuseaIcons.Repeat,
                    title = "推荐暂时无法加载",
                    description = "仍可搜索和播放，稍后可以重新加载。",
                    actionLabel = "重新加载",
                    onAction = vm::refresh,
                )
            }
        } else if (ui.failed) {
            item(key = "retry") {
                Text(
                    "推荐暂时无法补充 · 点此重试",
                    style = textStyle(13, 450, color = Ink.Sub),
                    modifier = Modifier
                        .fillMaxWidth()
                        .plainClickable { vm.refresh() }
                        .padding(horizontal = 20.dp, vertical = 14.dp),
                )
            }
        }
    }
}

@Composable
private fun HomeHeader() {
    val account by MuseaCore.account.collectAsStateWithLifecycle()
    val palette = LocalPalette.current
    val actions = LocalActions.current
    Row(
        Modifier.fillMaxWidth().height(60.dp).padding(start = 20.dp, end = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(MuseaIcons.LogoMark, "幕声", tint = palette.accent, modifier = Modifier.size(37.dp))
        Text(
            "Musea",
            style = TextStyle(
                fontFamily = FontFamily.Serif,
                fontSize = 27.sp,
                fontWeight = FontWeight.W700,
                letterSpacing = (-1.05).sp,
                color = palette.deep,
            ),
            modifier = Modifier.padding(start = 5.dp),
        )
        Spacer(Modifier.weight(1f))
        GlyphBtn(MuseaIcons.Paint, palette.deep, iconSize = 21.dp, width = 44.dp, height = 48.dp) { actions.openSheet(Sheet.Palette) }
        Box {
            GlyphBtn(MuseaIcons.Tune, Ink.Text, iconSize = 21.dp, width = 44.dp, height = 48.dp) { actions.openSheet(Sheet.Settings) }
            val updates = viewModel<app.musea.player.ui.sheets.UpdateViewModel>()
            if (updates.hasUpdate) Box(Modifier.align(Alignment.TopEnd).padding(top = 8.dp, end = 6.dp)
                .size(7.dp).background(palette.accent, androidx.compose.foundation.shape.CircleShape))
        }
        val loggedIn = account.name.isNotBlank()
        Box(
            Modifier.size(48.dp).clip(CircleShape)
                .semantics { contentDescription = if (loggedIn) "账号详情" else "登录 B 站" }
                .plainClickable { actions.openSheet(Sheet.Login) },
            contentAlignment = Alignment.Center,
        ) {
            if (loggedIn) {
                AccountAvatar(account, 32.dp)
            } else {
                Box(Modifier.size(32.dp).clip(CircleShape).background(Color.White)
                    .border(1.dp, Color(0x14223126), CircleShape), contentAlignment = Alignment.Center) {
                    Icon(MuseaIcons.User, null, tint = Ink.AccountText, modifier = Modifier.size(19.dp))
                }
            }
        }
    }
}

/** 问候语 + 「今天的推荐 · N 条精选 · 换一批」。补货在后台进行，不显示任何加载提示。 */
@Composable
private fun Greeting(count: Int, onNext: () -> Unit) {
    val account by MuseaCore.account.collectAsStateWithLifecycle()
    val palette = LocalPalette.current
    var hour by remember { mutableIntStateOf(Calendar.getInstance().get(Calendar.HOUR_OF_DAY)) }
    androidx.compose.runtime.LaunchedEffect(Unit) {
        while (true) {
            delay(60_000)
            hour = Calendar.getInstance().get(Calendar.HOUR_OF_DAY)
        }
    }
    val greeting = when {
        hour < 5 -> "夜深了"
        hour < 11 -> "早上好"
        hour < 14 -> "中午好"
        hour < 18 -> "下午好"
        else -> "晚上好"
    }
    Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {
        Text(
            if (account.name.isNotBlank()) "$greeting，${account.name}。" else "$greeting。",
            style = textStyle(23, 700, 1.25f, spacing = -0.5f, color = Ink.Text),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 6.dp),
        )
        Row(
            Modifier.fillMaxWidth().padding(top = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                if (hour < 5 || hour >= 18) "今晚的推荐" else "今天的推荐",
                style = textStyle(18, 650, 1.3f, spacing = -0.18f, color = Ink.Text),
            )
            Spacer(Modifier.weight(1f))
            if (count > 0) {
                Row(
                    Modifier.plainClickable(onClick = onNext).height(40.dp).padding(start = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("换一批", style = textStyle(13, 500, color = Ink.MetaAction))
                    Icon(MuseaIcons.Repeat, null, tint = Ink.MetaAction, modifier = Modifier.padding(start = 4.dp).size(16.dp))
                }
            }
        }
    }
}

private val HeroGradient = Brush.verticalGradient(
    0f to Color(0x42030706),
    0.28f to Color.Transparent,
    0.40f to Color(0x2308090C),
    0.72f to Color(0xCE070809),
    1f to Color(0xF5090B0D),
)

@Composable
private fun HeroCard(video: Video, onPlay: () -> Unit) {
    val origin = app.musea.player.ui.LocalCoverOrigin.current
    val key = "hero:" + video.bvid
    val radius = LocalPrefs.current.radiusDp.dp + 2.dp
    val shape = RoundedCornerShape(radius)
    BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {
        val width = maxWidth
        val height = (width * 0.56f).coerceIn(202.dp, 242.dp)
        Box(
            Modifier
                .fillMaxWidth()
                .height(height)
                .shadow(8.dp, shape, clip = true, ambientColor = Color(0x55332318), spotColor = Color(0x55332318))
                .plainClickable { origin.value = key; onPlay() },
        ) {
            Cover(video.cover, Modifier.fillMaxSize(), alignment = BiasAlignment(0f, -0.2f), sharedKey = key)
            Box(Modifier.fillMaxSize().background(HeroGradient))

            Row(
                Modifier
                    .align(Alignment.TopStart)
                    .offset(14.dp, 13.dp)
                    .widthIn(max = width * 0.65f)
                    .clip(RoundedCornerShape(24.dp))
                    .background(Color(0x7A101412))
                    .padding(horizontal = 10.dp, vertical = 7.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(MuseaIcons.Logo, null, tint = Ink.EyebrowIcon, modifier = Modifier.size(14.dp))
                Text(video.series.ifBlank { "今日推荐" }, maxLines = 1, overflow = TextOverflow.Ellipsis, style = textStyle(11, 500, spacing = 1f, color = Color.White), modifier = Modifier.padding(start = 6.dp))
            }

            val captionWidth = width - 88.dp
            Column(
                Modifier
                    .align(Alignment.BottomStart)
                    .offset(17.dp, (-17).dp)
                    .widthIn(max = captionWidth),
            ) {
                val long = video.headline.length > 13
                Text(
                    video.headline,
                    style = textStyle(if (long) 19 else 22, 700, 1.34f, spacing = -0.15f, color = Color.White),
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                val meta = listOf(video.upLine, video.duration).filter { it.isNotBlank() }.joinToString("　·　")
                if (meta.isNotEmpty()) {
                    Text(
                        meta,
                        style = textStyle(12, 400, color = Color(0xFFFFFCF7).copy(alpha = 0.9f)),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.padding(top = 6.dp),
                    )
                }
            }

            Box(
                Modifier
                    .align(Alignment.BottomEnd)
                    .offset(x = (-16).dp, y = (-17).dp)
                    .size(42.dp)
                    .clip(CircleShape)
                    .background(Color(0xFFFFFDF8))
                    .plainClickable { origin.value = key; onPlay() },
                contentAlignment = Alignment.Center,
            ) {
                Icon(MuseaIcons.Play, "播放", tint = Color(0xFF1D2420), modifier = Modifier.size(19.dp))
            }
        }
    }
}

@Composable
private fun Shelf(videos: List<Video>, onPlay: (Video) -> Unit) {
    val radius = LocalPrefs.current.radiusDp
    BoxWithConstraints(Modifier.fillMaxWidth().heightIn(min = 150.dp)) {
        val width = (maxWidth - 40.dp) * 0.45f
        LazyRow(
            contentPadding = PaddingValues(horizontal = 20.dp),
            horizontalArrangement = Arrangement.spacedBy(13.dp),
        ) {
            items(videos, key = { it.bvid }) { video -> AlbumCard(video, width, radius.dp, onClick = { onPlay(video) }) }
        }
    }
}

@Composable
private fun Faces(artists: List<ArtistInfo>, onPick: (ArtistInfo) -> Unit) {
    LazyRow(
        contentPadding = PaddingValues(start = 20.dp, end = 16.dp, top = 1.dp, bottom = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        items(artists, key = { it.name }) { artist ->
            Column(
                Modifier.width(73.dp).heightIn(min = 96.dp).plainClickable { onPick(artist) },
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Avatar(artist.name)
                Text(artist.name, style = textStyle(13, 550, 1.36f, color = Ink.Text),
                    modifier = Modifier.padding(top = 5.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    artist.tag,
                    style = textStyle(11, 400, color = Ink.Sub),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(top = 3.dp),
                )
            }
        }
    }
}
