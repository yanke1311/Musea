package app.musea.player.ui

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.SharedTransitionLayout
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.ui.layout.layout
import app.musea.player.ui.components.LocalMainVisible
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.musea.player.core.Prefs
import app.musea.player.playback.PlaybackEngine
import app.musea.player.playback.PlayerUiState
import app.musea.player.ui.components.Cover
import app.musea.player.ui.components.GlyphBtn
import app.musea.player.ui.components.favoritePulse
import app.musea.player.ui.components.LocalSharedScope
import app.musea.player.ui.components.plainClickable
import app.musea.player.ui.components.textStyle
import app.musea.player.ui.home.HomeScreen
import app.musea.player.ui.library.LibraryScreen
import app.musea.player.ui.player.NowCoverKey
import app.musea.player.ui.player.PlayerScreen
import app.musea.player.ui.search.SearchScreen
import app.musea.player.ui.search.SearchViewModel
import app.musea.player.ui.sheets.AppSheet
import app.musea.player.ui.theme.Ink
import app.musea.player.ui.theme.LocalPalette
import app.musea.player.ui.theme.MuseaIcons
import app.musea.player.ui.theme.MuseaPalette
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import musea.core.PlayState

private class Notice(val id: Long, val text: String)

/**
 * 整个应用的外壳：三个标签页 + 小播放条 + 导航栏，上面盖一层播放页，再往上是底部抽屉和提示条。
 */
@OptIn(ExperimentalSharedTransitionApi::class)
@Composable
fun MuseaRoot(engine: PlaybackEngine, prefs: Prefs, searchVm: SearchViewModel) {
    val state by engine.state.collectAsStateWithLifecycle()
    state.startupError?.let { error ->
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            app.musea.player.ui.components.StateCard(MuseaIcons.Repeat, "无法打开音乐库", error, "重试", { engine.restore() })
        }
        return
    }
    val updates = androidx.lifecycle.viewmodel.compose.viewModel<app.musea.player.ui.sheets.UpdateViewModel>()
    androidx.lifecycle.compose.LifecycleResumeEffect(updates) {
        updates.checkDaily()
        onPauseOrDispose { }
    }
    val palette = remember(prefs.family, prefs.tone) { MuseaPalette.of(prefs.family, prefs.tone) }
    var tab by rememberSaveable { mutableStateOf(Tab.HOME) }
    var playerOpen by rememberSaveable { mutableStateOf(false) }
    var sheet by rememberSaveable(stateSaver = androidx.compose.runtime.saveable.Saver<Sheet?, String>(
        save = { if (it == Sheet.Login) "bilibili" else (it as? Sheet.PlatformLogin)?.provider },
        restore = { Sheet.PlatformLogin(it) },
    )) { mutableStateOf<Sheet?>(null) }
    var notice by remember { mutableStateOf<Notice?>(null) }
    var noticeId by remember { mutableLongStateOf(0L) }
    /** 正在查这个视频有没有多个分 P，这时给一个「正在打开」的提示。 */
    var opening by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    fun toast(text: String) {
        notice = Notice(++noticeId, text)
    }

    // core 的提示（放不了、网络断了）走同一条提示条，按序号去重。
    var seenTick by remember { mutableIntStateOf(state.messageTick) }
    LaunchedEffect(state.messageTick) {
        if (seenTick != state.messageTick) {
            seenTick = state.messageTick
            if (state.message.isNotBlank()) toast(state.message)
        }
    }
    LaunchedEffect(notice?.id) {
        val current = notice ?: return@LaunchedEffect
        delay(2800)
        if (notice?.id == current.id) notice = null
    }

    // 通知栏权限只在前台播放用得到，开始放第一首的时候再问。
    val permissionLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
    var askedNotification by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(state.isPlaying) {
        if (state.isPlaying && !askedNotification && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            askedNotification = true
            permissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    // 播放页是深色的，状态栏和导航栏的图标要跟着变亮。
    val view = LocalView.current
    val focus = LocalFocusManager.current
    val listening = state.now.track?.takeIf { state.isPlaying }
    LaunchedEffect(listening?.bvid) {
        if (listening != null && listening.bvid.isNotBlank()) app.musea.player.core.Settings.rememberPlayed(listening.bvid, listening.videoTitle)
    }
    val playerShown = playerOpen && state.now.track != null
    val origin = remember { mutableStateOf<Any>(NowCoverKey) }
    LaunchedEffect(engine) {
        engine.opened.collect { id ->
            if (engine.state.value.now.track?.entryId == id) playerOpen = true
        }
    }
    LaunchedEffect(state.now.track == null) {
        if (state.now.track == null) playerOpen = false
    }
    LaunchedEffect(playerShown) { if (playerShown) focus.clearFocus() }
    LaunchedEffect(view, playerShown) {
        (view.context.findActivity())?.window?.let { window ->
            WindowCompat.getInsetsController(window, view).apply {
                isAppearanceLightStatusBars = !playerShown
                isAppearanceLightNavigationBars = !playerShown
            }
        }
    }

    val actions = remember(engine, searchVm) {
        AppActions(
            openPlayer = { playerOpen = true },
            openSheet = { sheet = it },
            play = { video ->
                scope.launch {
                    if (opening) return@launch
                    opening = true
                    try {
                        val episode = engine.episode(video.bvid)
                        if (episode.multiple) sheet = Sheet.Parts(video.bvid) else engine.playVideo(video.bvid)
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        sheet = Sheet.Parts(video.bvid)
                    } finally {
                        opening = false
                    }
                }
            },
            search = { term ->
                tab = Tab.SEARCH
                if (term.isNotBlank()) searchVm.submit(term)
            },
            openTab = { tab = it },
            toast = ::toast,
        )
    }

    CompositionLocalProvider(
        LocalPalette provides palette,
        LocalCoverOrigin provides origin,
        LocalEngine provides engine,
        LocalPlayerState provides state,
        LocalPrefs provides prefs,
        LocalActions provides actions,
    ) {
        val reduced = prefs.reduceMotion
        SharedTransitionLayout(Modifier.fillMaxSize()) {
            CompositionLocalProvider(LocalSharedScope provides if (reduced) null else this) {
                val opacity = animateFloatAsState(
                    if (playerShown) 1f else 0f,
                    tween(if (reduced) 100 else if (playerShown) 270 else 230),
                    label = "player",
                )
                Box(
                    Modifier
                        .fillMaxSize()
                        .background(Ink.Page)
                        .drawWithCache {
                            val brush = palette.pageBrush(size)
                            onDrawBehind { drawRect(brush) }
                        },
                ) {
                    // 播放页覆盖后隐藏底层，保留当前标签页和滚动位置。
                    val semantics = if (playerShown) Modifier.clearAndSetSemantics {} else Modifier
                    Box(Modifier.fillMaxSize().then(semantics).graphicsLayer {
                        alpha = if (playerShown && opacity.value == 1f) 0f else 1f
                    }) {
                        CompositionLocalProvider(LocalMainVisible provides !playerShown) {
                            MainPage(
                                tab = tab,
                                state = state,
                                prefs = prefs,
                                searchVm = searchVm,
                                onTab = { tab = it },
                                onOpenPlayer = { origin.value = NowCoverKey; playerOpen = true },
                            )
                        }
                    }
                    // 保留已测量的播放页。完全收起后不放置子树，避免绘制、触摸与无障碍焦点穿透。
                    if (state.now.track != null) {
                        val fading by remember(opacity) {
                            androidx.compose.runtime.derivedStateOf { opacity.value > 0f }
                        }
                        PlayerScreen(
                            contentVisible = playerShown || fading,
                            shown = playerShown,
                            onClose = { origin.value = NowCoverKey; playerOpen = false },
                            modifier = Modifier.layout { measurable, constraints ->
                                val page = measurable.measure(constraints)
                                layout(page.width, page.height) {
                                    if (playerShown || opacity.value > 0f) {
                                        page.placeWithLayer(0, 0) { alpha = opacity.value }
                                    }
                                }
                            },
                        )
                    }
                }
            }
        }

        sheet?.let { current ->
            CompositionLocalProvider(LocalDismissSheet provides { sheet = null }) { AppSheet(current) }
        }
        NoticeHost(
            notice = if (opening) Notice(-1, "正在打开…") else notice,
            lifted = state.now.track != null,
        )
    }
}

private tailrec fun Context.findActivity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.findActivity()
    else -> null
}

@Composable
private fun MainPage(
    tab: Tab,
    state: PlayerUiState,
    prefs: Prefs,
    searchVm: SearchViewModel,
    onTab: (Tab) -> Unit,
    onOpenPlayer: () -> Unit,
) {
    val active by app.musea.player.core.MuseaCore.active.collectAsStateWithLifecycle()
    val playableOnly by app.musea.player.core.MuseaCore.playableOnly.collectAsStateWithLifecycle()
    LaunchedEffect(active, playableOnly) { searchVm.sourcesChanged(active, playableOnly) }
    val tabState = rememberSaveableStateHolder()
    Column(Modifier.fillMaxSize().statusBarsPadding().imePadding()) {
        Box(Modifier.weight(1f)) {
            Crossfade(
                targetState = tab,
                animationSpec = tween(if (prefs.reduceMotion) 0 else 220),
                label = "tab",
            ) { current ->
                tabState.SaveableStateProvider(current.name) {
                    when (current) {
                        Tab.HOME -> HomeScreen()
                        Tab.SEARCH -> if (active.isNotEmpty()) SearchScreen(searchVm) else app.musea.player.ui.home.SourcePrompt()
                        Tab.LIBRARY -> LibraryScreen()
                    }
                }
            }
        }
        if (state.now.track != null) MiniPlayer(state, onOpenPlayer)
        NavBar(tab, onTab)
    }
}

private val MiniShape = RoundedCornerShape(18.dp)

/** 底部的小播放条：封面、标题、爱心、播放/暂停、队列，底边一条进度线。 */
@Composable
private fun MiniPlayer(state: PlayerUiState, onOpen: () -> Unit) {
    val palette = LocalPalette.current
    val engine = LocalEngine.current
    val actions = LocalActions.current
    val track = state.now.track ?: return

    Box(
        Modifier
            .padding(horizontal = 13.dp)
            .heightIn(min = 64.dp)
            .shadow(10.dp, MiniShape, ambientColor = Color(0x14202A23), spotColor = Color(0x1A262A26))
            .clip(MiniShape)
            .drawWithCache {
                // 107deg：从左上到右下的很淡的强调色渐变。
                val dx = 0.956f
                val dy = 0.292f
                val half = (size.width * dx + size.height * dy) / 2f
                val centerX = size.width / 2f
                val centerY = size.height / 2f
                val brush = Brush.linearGradient(
                    colorStops = arrayOf(0f to palette.tint, 1f to Color.White),
                    start = Offset(centerX - dx * half, centerY - dy * half),
                    end = Offset(centerX + dx * half, centerY + dy * half),
                )
                onDrawBehind { drawRect(brush) }
            }
            .border(1.dp, Color(0x0A192C20), MiniShape)
            .plainClickable(onClick = onOpen)
            .padding(start = 9.dp, end = 11.dp, top = 8.dp, bottom = 9.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Cover(track.cover, Modifier.size(44.dp), shape = RoundedCornerShape(10.dp), sharedKey = NowCoverKey)
            Column(Modifier.weight(1f).padding(start = 10.dp)) {
                Text(track.name, style = textStyle(14, 600, 1.32f, color = Ink.Text), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Row(Modifier.padding(top = 3.dp), verticalAlignment = Alignment.CenterVertically) {
                    app.musea.player.ui.components.SourceMark(track.provider, 13.dp)
                    Text(
                        track.upLine, Modifier.padding(start = 4.dp),
                        style = textStyle(12, 400, color = Ink.Text.copy(alpha = 0.63f)),
                        maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            GlyphBtn(if (state.now.favorite) MuseaIcons.HeartFilled else MuseaIcons.Heart, Ink.Heart, modifier = Modifier.favoritePulse(state.now.favorite), iconSize = 23.dp, width = 37.dp, height = 44.dp) {
                engine.toggleFavorite()
            }
            Box(Modifier.width(37.dp).height(44.dp).plainClickable { engine.togglePlayPause() }, contentAlignment = Alignment.Center) {
                if (state.now.state == PlayState.LOADING) {
                    CircularProgressIndicator(Modifier.size(18.dp), color = palette.deep, strokeWidth = 2.dp, trackColor = Color.Transparent)
                } else {
                    Icon(if (state.playWhenReady) MuseaIcons.Pause else MuseaIcons.Play, "播放或暂停", tint = Ink.Text, modifier = Modifier.size(21.dp))
                }
            }
            GlyphBtn(MuseaIcons.Queue, Ink.Text, iconSize = 22.dp, width = 37.dp, height = 44.dp) { actions.openSheet(Sheet.Queue) }
        }
        val progress = engine.progress.collectAsStateWithLifecycle()
        Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(2.dp).drawBehind {
            val value = progress.value
            if (value.durationMs > 0) {
                val fraction = (value.positionMs.toFloat() / value.durationMs).coerceIn(0f, 1f)
                drawRect(palette.accent, size = size.copy(width = size.width * fraction))
            }
        })
    }
}

/** 底部导航：图标 22 + 10.5sp 的文字，选中的是深色加粗、图标里填一层淡色。 */
@Composable
private fun NavBar(tab: Tab, onTab: (Tab) -> Unit) {
    val palette = LocalPalette.current
    Row(
        // 先留出系统导航栏的内边距，再定 69dp 的高度；顺序反了文字会被挤出可见范围。
        Modifier.fillMaxWidth().background(Ink.Page).navigationBarsPadding().height(69.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Tab.entries.forEach { item ->
            val active = item == tab
            val color = if (active) palette.deep else Ink.Text.copy(alpha = 0.57f)
            val (icon, filled) = when (item) {
                Tab.HOME -> MuseaIcons.Home to MuseaIcons.HomeFilled
                Tab.SEARCH -> MuseaIcons.Search to MuseaIcons.SearchFilled
                Tab.LIBRARY -> MuseaIcons.Library to null
            }
            Column(
                Modifier.weight(1f).fillMaxHeight().plainClickable { onTab(item) },
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                Box(contentAlignment = Alignment.Center) {
                    // 先铺实心的淡色，再描一遍轮廓，就是交互稿里选中图标的画法。
                    if (active) {
                        filled?.let { Icon(it, null, tint = palette.tint, modifier = Modifier.size(22.dp)) }
                    }
                    Icon(icon, null, tint = color, modifier = Modifier.size(22.dp))
                }
                Text(
                    item.label,
                    style = textStyle(11.5f, if (active) 600 else 450, color = color),
                    modifier = Modifier.padding(top = 3.dp),
                )
            }
        }
    }
}

/** 悬在底部中间的提示条，在小播放条（或导航栏）上方。 */
@Composable
private fun NoticeHost(notice: Notice?, lifted: Boolean) {
    val inset = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
        AnimatedVisibility(
            visible = notice != null,
            enter = fadeIn(tween(180)) + slideInVertically(tween(220)) { it / 3 },
            exit = fadeOut(tween(200)),
            modifier = Modifier.padding(bottom = inset + if (lifted) 152.dp else 86.dp),
        ) {
            Text(
                notice?.text.orEmpty(),
                style = textStyle(13, 400, 1.4f, color = Color.White),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .widthIn(max = 330.dp)
                    .clip(RoundedCornerShape(20.dp))
                    .background(Color(0xED121916))
                    .padding(horizontal = 16.dp, vertical = 10.dp),
            )
        }
    }
}
