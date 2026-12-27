package app.musea.player.ui.home

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.pager.*
import androidx.compose.foundation.shape.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.BiasAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.musea.player.core.*
import app.musea.player.ui.*
import app.musea.player.ui.components.*
import app.musea.player.ui.theme.Ink
import app.musea.player.ui.theme.LocalPalette
import app.musea.player.ui.theme.MuseaIcons
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.util.Calendar
import musea.core.SearchItem
import musea.core.CatalogKind

@Composable
fun SourcePrompt() {
    val actions = LocalActions.current
    val restoring by MuseaCore.restoring.collectAsStateWithLifecycle()
    Column {
        HomeHeader()
        if (restoring) LoadingRows()
        else StateCard(MuseaIcons.User, "想听点什么？", "登录音乐平台，发现喜欢的音乐和现场。", "管理音源与账号", { actions.openSheet(Sheet.Settings) })
    }
}
@Composable
fun HomeScreen(vm: HomeViewModel = viewModel()) {
    val ui by vm.ui.collectAsStateWithLifecycle()
    val ids by MuseaCore.active.collectAsStateWithLifecycle()
    val restoring by MuseaCore.restoring.collectAsStateWithLifecycle()
    val music = ids.filter { it != "bilibili" }
    if (ids.isEmpty() && (!restoring || ui.lists.isEmpty() && ui.daily.isEmpty())) { SourcePrompt();return }
    var page by rememberSaveable { mutableStateOf("首页") }
    var playlist by remember { mutableStateOf<SearchItem?>(null) }
    var listOffset by remember(ui.source) { mutableIntStateOf(0) }
    var dailyOffset by remember(ui.source) { mutableIntStateOf(0) }
    val actions=LocalActions.current
    val engine=LocalEngine.current
    val scope=rememberCoroutineScope()
    val listState=rememberLazyListState()
    val palette=LocalPalette.current
    val visible=LocalMainVisible.current
    val sectionPadding=Modifier.padding(horizontal=20.dp)
    BackHandler(enabled=visible && (page!="首页" || playlist!=null)) {
        if (playlist!=null) playlist=null else page="首页"
    }
    LifecycleResumeEffect(Unit) { vm.resume();onPauseOrDispose {} }
    DisposableEffect(page,visible) {
        vm.full(page=="音乐现场" && visible)
        onDispose { vm.full(false) }
    }
    LaunchedEffect(ids) {
        if (playlist?.provider !in ids) playlist=null
        if (music.isEmpty() && page in listOf("排行榜","每日推荐","推荐歌单")) page="首页"
    }
    fun openList(row:SearchItem) { if (row.provider in ids) playlist=row }
    fun playList(row:SearchItem) {
        if(row.provider !in ids)return
        scope.launch {
            val items=optional { MuseaCore.catalog { it.catalog(row.provider,CatalogKind.PLAYLIST,row.id) } }
            if(items.isNullOrEmpty()) actions.toast("未能获取歌单，请重试") else engine.playTracks(items)
        }
    }
    playlist?.let { CatalogScreen("歌单", it, music) {playlist=null};return }
    if (page=="排行榜" && music.isNotEmpty()) {
        CatalogScreen(page,null,music) {page="首页"}
        return
    }
    val artistLabel = when {
        music.isEmpty() -> "音乐 UP 主"
        "bilibili" in ids -> "艺人与 UP 主"
        else -> "推荐艺人"
    }
    if (page!="首页") {
        key(page) {
            LazyColumn(Modifier.fillMaxSize(),contentPadding=PaddingValues(bottom=20.dp)) {
                item { PageHeading(if (page == "艺人与 UP 主") artistLabel else page) {page="首页"} }
                if(page!="音乐现场" && music.isNotEmpty()) item { SourceTabs(music,ui.source,onChange=vm::source) }
                when (page) {
                    "每日推荐" -> {
                        item { PlayAll(ui.daily) }
                        itemsIndexed(ui.daily, key={_,r->r.key}) { index,row -> CatalogRow(row,index+1) }
                    }
                    "推荐歌单" -> items(ui.lists.chunked(3)) { albums ->
                        Row(Modifier.fillMaxWidth().padding(horizontal=20.dp,vertical=8.dp),horizontalArrangement=Arrangement.spacedBy(12.dp)) {
                            albums.forEach { Album(it,Modifier.weight(1f)) {openList(it)} }
                            repeat(3-albums.size){Spacer(Modifier.weight(1f))}
                        }
                    }
                    "艺人与 UP 主" -> items(ui.artists.chunked(4)) { artists ->
                        Row(Modifier.fillMaxWidth().padding(horizontal=16.dp,vertical=12.dp),horizontalArrangement=Arrangement.SpaceAround) {
                            artists.forEach { Person(it) }
                        }
                    }
                    "音乐现场" -> liveShelf(ui,true,vm)
                }
                if(page!="音乐现场" && ui.loading && ui.daily.isEmpty()) item {LoadingRows()}
            }
        }
        return
    }
    LazyColumn(Modifier.fillMaxSize(),state=listState,contentPadding=PaddingValues(bottom=22.dp),
        verticalArrangement=Arrangement.spacedBy(6.dp)) {
        item { HomeHeader() }
        item { Greeting() }
        if(music.isNotEmpty() || ui.lists.isNotEmpty()) {
            item { SourceTabs(music,ui.source,onChange=vm::source) }
            item {
                val heroes=ui.lists.take(5)
                if(heroes.isNotEmpty()) key(ui.source) {
                    val pager=rememberPagerState { heroes.size }
                    Box {
                        HorizontalPager(pager) { i -> HeroCard(heroes[i],{openList(heroes[i])},{playList(heroes[i])}) }
                        Row(Modifier.align(Alignment.BottomCenter).padding(bottom=10.dp),horizontalArrangement=Arrangement.spacedBy(5.dp)) {
                            repeat(heroes.size){i-> Box(Modifier.height(5.dp).width(if(pager.currentPage==i)15.dp else 5.dp)
                                .background(Color.White.copy(alpha=if(pager.currentPage==i)1f else .52f), CircleShape))}
                        }
                    }
                } else if(ui.loading) Skeleton(sectionPadding.fillMaxWidth().height(202.dp),20.dp)
                else StateCard(MuseaIcons.Repeat,"暂无推荐歌单","可以稍后重试","重新加载",{vm.reload()})
            }
        }
        item {
            Row(Modifier.fillMaxWidth().padding(horizontal=12.dp,vertical=10.dp),horizontalArrangement=Arrangement.SpaceEvenly) {
                val shortcuts = buildList {
                    if(music.isNotEmpty()){ add("每日推荐" to MuseaIcons.Lyric); add("排行榜" to MuseaIcons.Logo) }
                    add("艺人与 UP 主" to MuseaIcons.User)
                    add("音乐现场" to MuseaIcons.Video)
                }
                shortcuts.forEach { (label,icon) ->
                    Column(Modifier.weight(1f).plainClickable {page=label}, horizontalAlignment=Alignment.CenterHorizontally) {
                        Box(Modifier.size(46.dp).background(palette.tint,RoundedCornerShape(16.dp)),contentAlignment=Alignment.Center) {
                            Icon(icon,null,Modifier.size(22.dp),tint=palette.deep)
                        }
                        Text(if(label=="艺人与 UP 主") (if(music.isEmpty()) "音乐 UP 主" else if("bilibili" in ids)"艺人与 UP" else "艺人") else label,
                            Modifier.padding(top=6.dp),style=textStyle(12,550,color=Ink.Text),maxLines=1)
                    }
                }
            }
        }
        if(ui.lists.isNotEmpty() || ui.loading && music.isNotEmpty()) {
            item { ShelfTitle("为你推荐的歌单",{page="推荐歌单"}) {
                if(ui.lists.size>3)listOffset=(listOffset+3)%ui.lists.size else vm.reload()
            } }
            item {
                BoxWithConstraints(Modifier.fillMaxWidth()) {
                    val w=(maxWidth-64.dp)/3
                    val cards=ui.lists.rotate(listOffset)
                    key(listOffset,ui.source) {
                        LazyRow(contentPadding=PaddingValues(horizontal=20.dp),horizontalArrangement=Arrangement.spacedBy(12.dp)) {
                            if(cards.isEmpty())items(3){Skeleton(Modifier.size(w),14.dp)}
                            else items(cards){row-> Album(row,Modifier.width(w)){openList(row)} }
                        }
                    }
                }
            }
        }
        if(ui.daily.isNotEmpty() || ui.loading && music.isNotEmpty()){
            item { ShelfTitle("每日推荐",{page="每日推荐"}){dailyOffset+=4} }
            if(ui.daily.isEmpty())item {LoadingRows()}
            else items(ui.daily.rotate(dailyOffset).take(4)){CatalogRow(it)}
        }
        if(ui.artists.isNotEmpty() || ui.loading) {
            item {SectionHeader(artistLabel,sectionPadding,"全部"){page="艺人与 UP 主"}}
            item {
                LazyRow(contentPadding=PaddingValues(horizontal=20.dp),horizontalArrangement=Arrangement.spacedBy(13.dp)) {
                    if(ui.artists.isEmpty())items(5){ Skeleton(Modifier.size(68.dp),34.dp) }
                    else items(ui.artists){Person(it)}
                }
            }
        }
        liveShelf(ui,false,vm){page="音乐现场"}
        item { ListeningLetter() }
    }
}

private fun <T> List<T>.rotate(offset:Int):List<T> {
    if(isEmpty())return this
    val n=offset%size
    return drop(n)+take(n)
}

@Composable
private fun ListeningLetter() {
    val actions=LocalActions.current
    var index by rememberSaveable { mutableIntStateOf(0) }
    val letters=listOf(
        "海浪" to "坐过一站也没关系，等这首歌放完，再沿着河边慢慢走回去。",
        "旅行的意义" to "列车穿过隧道，阳光一下落在对面的空座上。那一刻我才发现，耳机里的歌已经陪我走了好远。"
    )
    val (song,text)=letters[index%letters.size]
    val palette=LocalPalette.current
    Column(Modifier.fillMaxWidth().padding(horizontal=20.dp,vertical=12.dp).clip(RoundedCornerShape(18.dp))
        .background(palette.tint).plainClickable {actions.search(song)}.padding(16.dp)) {
        Row(verticalAlignment=Alignment.CenterVertically) {
            Text("听歌来信",Modifier.weight(1f),style=textStyle(13,650,spacing=2f,color=palette.deep))
            GlyphBtn(MuseaIcons.Repeat,palette.deep,iconSize=16.dp,width=32.dp,height=30.dp){index++}
        }
        Text(text,style=TextStyle(fontFamily=FontFamily.Serif,fontSize=16.sp,lineHeight=28.sp,color=Ink.Text))
        Text("《$song》 · 幕声编辑部",Modifier.padding(top=12.dp),style=textStyle(12,color=Ink.Sub))
    }
}

@Composable
private fun HomeHeader() {
    val accounts by MuseaCore.profiles.collectAsStateWithLifecycle()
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
        val active by MuseaCore.active.collectAsStateWithLifecycle()
        val faces = active.mapNotNull(accounts::get)
        Box(
            Modifier.size(48.dp).clip(CircleShape)
                .semantics { contentDescription = "管理音源与账号" }
                .plainClickable { actions.openSheet(Sheet.Settings) },
            contentAlignment = Alignment.Center,
        ) {
            if (faces.isNotEmpty()) {
                JoinedAvatar(faces)
            } else {
                Box(Modifier.size(32.dp).clip(CircleShape).background(Color.White)
                    .border(1.dp, Color(0x14223126), CircleShape), contentAlignment = Alignment.Center) {
                    Icon(MuseaIcons.User, null, tint = Ink.AccountText, modifier = Modifier.size(19.dp))
                }
            }
        }
    }
}

@Composable
private fun Greeting() {
    val profiles by MuseaCore.profiles.collectAsStateWithLifecycle()
    val preferred by MuseaCore.preferred.collectAsStateWithLifecycle()
    val account = profiles[preferred] ?: MuseaCore.Account()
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
            if (account.name.isNotBlank()) "$greeting，${account.name}" else "$greeting",
            style = textStyle(26, 700, 1.25f, spacing = -0.5f, color = Ink.Text),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 6.dp),
        )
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
private fun HeroCard(video: SearchItem, onOpen: () -> Unit, onPlay: () -> Unit) {
    val origin = app.musea.player.ui.LocalCoverOrigin.current
    val key = "hero:" + video.provider + ":" + video.id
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
                .plainClickable(onClick = onOpen),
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
                Text("今日精选", maxLines = 1, overflow = TextOverflow.Ellipsis, style = textStyle(11, 500, spacing = 1f, color = Color.White), modifier = Modifier.padding(start = 6.dp))
            }

            val captionWidth = width - 88.dp
            Column(
                Modifier
                    .align(Alignment.BottomStart)
                    .offset(17.dp, (-17).dp)
                    .widthIn(max = captionWidth),
            ) {
                val long = video.title.length > 13
                Text(
                    video.title,
                    style = textStyle(if (long) 19 else 22, 700, 1.34f, spacing = -0.15f, color = Color.White),
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                val meta = listOf(providerName(video.provider), "播放歌单").filter { it.isNotBlank() }.joinToString("　·　")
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
