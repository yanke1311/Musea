package app.musea.player.ui.home

import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import app.musea.player.ui.components.AccountAvatar
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import app.musea.player.ui.theme.Ink
import app.musea.player.ui.theme.MuseaIcons
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import musea.core.starterArtists
import musea.core.starterPicks

data class HomeUi(
    val picks: List<Video> = emptyList(),
    val artists: List<ArtistInfo> = emptyList(),
    val group: Int = 0,
    /** 主推卡当前轮到第几个推荐。 */
    val hero: Int = 0,
    val loading: Boolean = true,
    val failed: Boolean = false,
)

class HomeViewModel : ViewModel() {
    private val _ui = MutableStateFlow(HomeUi())
    val ui: StateFlow<HomeUi> = _ui.asStateFlow()

    init {
        // 先用内置数据把页面填上，再联网换成最新推荐。
        viewModelScope.launch {
            val starter = runCatching { MuseaCore.call { starterPicks() } }.getOrDefault(emptyList()).map { it.toVideo() }
            val artists = runCatching { MuseaCore.call { starterArtists() } }.getOrDefault(emptyList())
                .map { ArtistInfo(it.name, it.tag) }
            _ui.update { HomeUi(picks = starter, artists = artists) }
            refresh()
        }
    }

    fun refresh() {
        viewModelScope.launch {
            runCatching { MuseaCore.search { it.discover("") } }.onSuccess { list ->
                if (list.isNotEmpty()) {
                    _ui.update { it.copy(picks = list.distinctVideos(), hero = 0, loading = false, failed = false) }
                } else {
                    _ui.update { it.copy(loading = false) }
                }
            }.onFailure {
                _ui.update { it.copy(loading = false, failed = true) }
            }
            runCatching { MuseaCore.search { it.discoverArtists("") } }.onSuccess { found ->
                if (found.isNotEmpty()) {
                    _ui.update { state ->
                        // 新发现的艺人接在后面，已经显示的那一组不会跳走。
                        state.copy(artists = (state.artists + found.map { ArtistInfo(it.name, it.tag) }).distinctBy { it.name })
                    }
                }
            }
        }
    }

    fun anotherGroup() = _ui.update { state ->
        val groups = (state.artists.size + 5) / 6
        if (groups == 0) state else state.copy(group = (state.group + 1) % groups)
    }

    fun anotherHero() = _ui.update { state ->
        if (state.picks.isEmpty()) state else state.copy(hero = (state.hero + 1) % state.picks.size)
    }
}

@Composable
fun HomeScreen(vm: HomeViewModel = viewModel()) {
    val ui by vm.ui.collectAsStateWithLifecycle()
    val actions = LocalActions.current
    val player = LocalPlayerState.current

    val hero = ui.picks.getOrNull(ui.hero)
    val rest = ui.picks.filterIndexed { index, _ -> index != ui.hero }
    val faces = ui.artists.drop(ui.group * 6).take(6).ifEmpty { ui.artists.take(6) }

    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) {
        item(key = "header") { HomeHeader() }
        if (hero != null) {
            item(key = "hero:${hero.bvid}") {
                HeroCard(
                    video = hero,
                    onPlay = { actions.play(hero) },
                    onShuffle = vm::anotherHero,
                )
            }
        }
        if (ui.failed) {
            item(key = "offline") {
                StateCard(
                    icon = MuseaIcons.Repeat,
                    title = "推荐暂时无法加载",
                    description = "仍可搜索和播放，稍后可以重新加载。",
                    actionLabel = "重新加载",
                    onAction = vm::refresh,
                )
            }
        }
        if (rest.isNotEmpty()) {
            item(key = "shelf-head") {
                SectionHeader("音乐精选", Modifier.padding(horizontal = 20.dp), actionLabel = "全部") { actions.search("") }
            }
            item(key = "shelf") { Shelf(rest.take(6)) { actions.play(it) } }
        }
        if (faces.isNotEmpty()) {
            item(key = "people-head") {
                SectionHeader(
                    "找艺人与音乐 UP 主",
                    Modifier.padding(horizontal = 20.dp),
                    actionLabel = "换一组",
                    actionIcon = MuseaIcons.Repeat,
                    onAction = vm::anotherGroup,
                )
            }
            item(key = "faces") { Faces(faces) { actions.search(it.name) } }
        }
        val more = rest.drop(6)
        if (more.isNotEmpty()) {
            item(key = "more-head") {
                SectionHeader("更多音乐视频", Modifier.padding(horizontal = 20.dp)) { actions.search("") }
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
        GlyphBtn(MuseaIcons.Tune, Ink.Text, iconSize = 21.dp, width = 44.dp, height = 48.dp) { actions.openSheet(Sheet.Settings) }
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

private val HeroGradient = Brush.verticalGradient(
    0f to Color(0x42030706),
    0.28f to Color.Transparent,
    0.40f to Color(0x0A08090C),
    0.72f to Color(0xCE070809),
    1f to Color(0xF5090B0D),
)

@Composable
private fun HeroCard(video: Video, onPlay: () -> Unit, onShuffle: () -> Unit) {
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
                    .clip(RoundedCornerShape(24.dp))
                    .background(Color(0x7A101412))
                    .padding(horizontal = 10.dp, vertical = 7.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(MuseaIcons.Logo, null, tint = Ink.EyebrowIcon, modifier = Modifier.size(14.dp))
                Text("今日推荐", style = textStyle(11, 500, spacing = 1f, color = Color.White), modifier = Modifier.padding(start = 6.dp))
            }

            GlyphBtn(
                MuseaIcons.Repeat,
                Color.White,
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .offset(x = (-13).dp, y = 12.dp)
                    .clip(CircleShape)
                    .background(Color(0x90111117))
                    .border(1.dp, Color.White.copy(alpha = 0.13f), CircleShape),
                iconSize = 15.dp,
                width = 32.dp,
                height = 32.dp,
                onClick = onShuffle,
            )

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
                    style = textStyle(if (long) 18 else 20, 650, 1.34f, spacing = -0.15f, color = Color.White),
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
            horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(13.dp),
        ) {
            items(videos, key = { it.bvid }) { video -> AlbumCard(video, width, radius.dp, onClick = { onPlay(video) }) }
        }
    }
}

@Composable
private fun Faces(artists: List<ArtistInfo>, onPick: (ArtistInfo) -> Unit) {
    LazyRow(contentPadding = PaddingValues(start = 14.dp, end = 16.dp, top = 1.dp, bottom = 6.dp)) {
        items(artists, key = { it.name }) { artist ->
            Column(
                Modifier.width(73.dp).heightIn(min = 96.dp).plainClickable { onPick(artist) },
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Avatar(artist.name)
                Text(artist.name, style = textStyle(12.5f, 550, 1.36f, color = Ink.Text),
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
