package app.musea.player.ui.library

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import app.musea.player.core.MuseaCore
import app.musea.player.core.PlaylistInfo
import app.musea.player.core.TrackInfo
import app.musea.player.core.toInfo
import app.musea.player.ui.LocalActions
import app.musea.player.ui.LocalEngine
import app.musea.player.ui.LocalPlayerState
import app.musea.player.ui.Sheet
import app.musea.player.ui.components.GlyphBtn
import app.musea.player.ui.components.StateCard
import app.musea.player.ui.components.TrackRow
import app.musea.player.ui.components.plainClickable
import app.musea.player.ui.components.textStyle
import app.musea.player.ui.theme.Ink
import app.musea.player.ui.theme.LocalPalette
import app.musea.player.ui.theme.MuseaIcons
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import app.musea.player.core.userText

data class LibraryUi(
    val favorites: List<TrackInfo> = emptyList(),
    val recent: List<TrackInfo> = emptyList(),
    val playlists: List<PlaylistInfo> = emptyList(),
    val error: String? = null,
    val loaded: Boolean = false,
    val tab: Int = 0,
)

class LibraryViewModel : ViewModel() {
    private val _ui = MutableStateFlow(LibraryUi())
    val ui: StateFlow<LibraryUi> = _ui.asStateFlow()

    fun select(tab: Int) = _ui.update { it.copy(tab = tab) }

    fun refresh() = updateLibrary {}
    fun unfavorite(track: TrackInfo) = updateLibrary { it.removeFavorite(track.key); MuseaCore.favoriteChanged(track.key, false) }
    fun save(name: String) = updateLibrary { it.savePlaylist(name.trim()) }
    fun delete(id: Long) = updateLibrary { it.deletePlaylist(id) }

    private fun updateLibrary(change: (musea.core.PlayerLibrary) -> Unit) = viewModelScope.launch {
        try {
            val (favorites, playlists, recent) = MuseaCore.library { library ->
                change(library)
                Triple(library.favorites().map { it.toInfo() }, library.playlists().map { PlaylistInfo(it.id, it.name, it.count) }, library.recent().map { it.toInfo() })
            }
            _ui.update { it.copy(favorites = favorites, playlists = playlists, recent = recent, loaded = true, error = null) }
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            _ui.update { it.copy(error = e.userText()) }
        }
    }
}

@Composable
fun LibraryScreen(vm: LibraryViewModel = viewModel()) {
    val ui by vm.ui.collectAsStateWithLifecycle()
    val actions = LocalActions.current
    val engine = LocalEngine.current
    val player = LocalPlayerState.current
    var naming by remember { mutableStateOf(false) }

    val active by MuseaCore.active.collectAsStateWithLifecycle()
    var filter by remember(active) { mutableStateOf("") }
    val recent = ui.recent.filter { it.provider in active && (filter.isEmpty() || filter == it.provider) }
    val favorites = ui.favorites.filter { it.provider in active && (filter.isEmpty() || filter == it.provider) }
    LaunchedEffect(player.now.favorite, player.now.session, player.isPlaying, active) { vm.refresh() }

    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().height(54.dp).padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
            TabLabel("我喜欢的音乐", ui.tab == 0) { vm.select(0) }
            Spacer(Modifier.width(20.dp))
            TabLabel("最近播放", ui.tab == 2) { vm.select(2) }
            Spacer(Modifier.width(20.dp))
            TabLabel("本地歌单", ui.tab == 1) { vm.select(1) }
        }
        if (ui.tab != 1) app.musea.player.ui.components.SourceTabs(active, filter, "全部") { filter = it }
        ui.error?.let { message ->
            Text("$message · 重新加载", modifier = Modifier.plainClickable { vm.refresh() }.padding(18.dp), color = Ink.Sub)
        }
        when (ui.tab) {
            2 -> LazyColumn(Modifier.fillMaxSize()) {
                if (recent.isEmpty()) item { StateCard(MuseaIcons.Repeat, "最近播放", "还没有播放记录", null, {}) }
                items(recent.size, key = { recent[it].key }) { index ->
                    val track = recent[index]
                    TrackRow(track = track, active = player.now.track?.key == track.key,
                        onClick = { engine.playRecent(track.key) }, modifier = Modifier.padding(horizontal = 20.dp), trailing = {})
                }
            }
            0 -> LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) {
                if (favorites.isEmpty()) {
                    item { if (ui.loaded) StateCard(MuseaIcons.Heart, "还没有喜欢的音乐", "点按播放器的爱心，把喜欢的曲目留在本机。", null, {}) }
                } else {
                    item { PillButton("播放全部") { engine.playFavorites(all = true, source = filter) } }
                    items(favorites.size, key = { favorites[it].key }) { index ->
                        val track = favorites[index]
                        val current = player.now.track?.key == track.key
                        TrackRow(
                            track = track,
                            active = current,
                            onClick = { engine.playFavorites(all = false, key = track.key) },
                            modifier = Modifier.padding(horizontal = 20.dp),
                            trailing = { GlyphBtn(MuseaIcons.HeartFilled, Ink.Heart, iconSize = 23.dp) { if (current && player.now.favorite) engine.toggleFavorite() else vm.unfavorite(track) } },
                        )
                    }
                }
            }
            else -> LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = 4.dp, bottom = 16.dp)) {
                item {
                    Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 2.dp)) {
                        if (player.queue.isNotEmpty()) {
                            PillButton("＋ 保存队列为歌单") { naming = true }
                        }
                        if (player.now.track != null) {
                            PillButton("播放队列") { actions.openSheet(Sheet.Queue) }
                        }
                    }
                }
                if (ui.playlists.isEmpty()) {
                    item {
                        StateCard(
                            MuseaIcons.Library,
                            "还没有本地歌单",
                            "用当前队列创建第一张歌单。",
                            if (player.queue.isEmpty()) null else "保存队列为歌单",
                            { naming = true },
                        )
                    }
                } else {
                    items(ui.playlists.size, key = { ui.playlists[it].id }) { index ->
                        val list = ui.playlists[index]
                        Row(
                            Modifier.fillMaxWidth().heightIn(min = 54.dp).padding(horizontal = 20.dp, vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                list.name,
                                style = textStyle(14, 600, color = Ink.Text),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                            Text("${list.count} 首", style = textStyle(12, 400, color = Ink.Sub))
                            Text(
                                "加入队列",
                                style = textStyle(13, 500, color = LocalPalette.current.deep),
                                modifier = Modifier.plainClickable { engine.loadPlaylist(list.id) }.padding(horizontal = 10.dp, vertical = 10.dp),
                            )
                            Text(
                                "删除",
                                style = textStyle(13, 500, color = Ink.Text),
                                modifier = Modifier.plainClickable { vm.delete(list.id) }.padding(horizontal = 10.dp, vertical = 10.dp),
                            )
                        }
                    }
                }
            }
        }
    }

    if (naming) {
        NameDialog(
            initial = "我的歌单",
            onDismiss = { naming = false },
            onSave = { name ->
                naming = false
                if (name.isNotBlank()) vm.save(name) else actions.toast("请输入歌单名称")
            },
        )
    }
}

@Composable
private fun TabLabel(text: String, active: Boolean, onClick: () -> Unit) {
    val palette = LocalPalette.current
    Text(
        text,
        style = textStyle(15, if (active) 600 else 400, color = if (active) palette.deep else Ink.Text),
        modifier = Modifier.plainClickable(onClick = onClick).padding(vertical = 10.dp),
    )
}

@Composable
private fun PillLabel(text: String, color: Color, onClick: () -> Unit) {
    Box(
        Modifier
            .heightIn(min = 36.dp)
            .shadow(1.dp, RoundedCornerShape(12.dp), clip = true)
            .background(Color.White)
            .clip(RoundedCornerShape(12.dp))
            .plainClickable(onClick = onClick)
            .padding(horizontal = 11.dp, vertical = 8.dp),
    ) {
        Text(text, style = textStyle(13, 400, color = color), maxLines = 1)
    }
}

@Composable
private fun PillButton(text: String, onClick: () -> Unit) {
    val palette = LocalPalette.current
    Row(Modifier.padding(end = 7.dp)) { PillLabel(text, palette.deep, onClick) }
}

@Composable
private fun NameDialog(initial: String, onDismiss: () -> Unit, onSave: (String) -> Unit) {
    val palette = LocalPalette.current
    var name by remember { mutableStateOf(initial) }
    Dialog(onDismissRequest = onDismiss) {
        Surface(shape = RoundedCornerShape(22.dp), color = palette.paper) {
            Column(Modifier.padding(22.dp)) {
                Text("保存队列为歌单", style = textStyle(18, 600, color = Ink.Text))
                Box(
                    Modifier
                        .fillMaxWidth()
                        .padding(top = 16.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(Color(0x22888888))
                        .padding(horizontal = 14.dp, vertical = 14.dp),
                ) {
                    BasicTextField(
                        value = name,
                        onValueChange = { name = it },
                        singleLine = true,
                        textStyle = TextStyle(fontSize = 14.sp, color = Ink.Text),
                        cursorBrush = SolidColor(palette.deep),
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                        keyboardActions = KeyboardActions(onDone = { onSave(name) }),
                    )
                }
                Row(Modifier.fillMaxWidth().padding(top = 18.dp), horizontalArrangement = androidx.compose.foundation.layout.Arrangement.End) {
                    Text("取消", style = textStyle(14, 500, color = Ink.Sub), modifier = Modifier.plainClickable(onClick = onDismiss).padding(10.dp))
                    Text(
                        "保存",
                        style = textStyle(14, 600, color = palette.deep),
                        modifier = Modifier.plainClickable { onSave(name) }.padding(10.dp),
                    )
                }
            }
        }
    }
}
