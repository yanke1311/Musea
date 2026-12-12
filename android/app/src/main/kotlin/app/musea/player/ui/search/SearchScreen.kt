package app.musea.player.ui.search

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import app.musea.player.core.MuseaCore
import app.musea.player.core.Settings
import app.musea.player.core.Video
import app.musea.player.core.toVideo
import app.musea.player.ui.LocalActions
import app.musea.player.ui.LocalPlayerState
import app.musea.player.ui.Sheet
import app.musea.player.ui.components.GlyphBtn
import app.musea.player.ui.components.MoreButton
import app.musea.player.ui.components.StateCard
import app.musea.player.ui.components.VideoRow
import app.musea.player.ui.components.plainClickable
import app.musea.player.ui.components.textStyle
import app.musea.player.ui.theme.Ink
import app.musea.player.ui.theme.LocalPalette
import app.musea.player.ui.theme.MuseaIcons
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class SearchUi(
    val query: String = "",
    val results: List<Video> = emptyList(),
    val loading: Boolean = false,
    /** 已经提交过搜索：显示结果而不是历史和推荐。 */
    val nextPage: Int = 0,
    val searched: Boolean = false,
    val failed: Boolean = false,
)

class SearchViewModel : ViewModel() {
    private val _ui = MutableStateFlow(SearchUi())
    val ui: StateFlow<SearchUi> = _ui.asStateFlow()

    val history: StateFlow<List<String>> = Settings.history
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), emptyList())

    private var request: kotlinx.coroutines.Job? = null

    fun submit(raw: String) {
        request?.cancel()
        val term = raw.trim()
        _ui.update { it.copy(query = term, searched = term.isNotEmpty(), results = emptyList(),
            loading = term.isNotEmpty(), failed = false, nextPage = 0) }
        if (term.isNotEmpty()) fetch(term, 1)
    }

    fun more() {
        val current = ui.value
        if (!current.loading && current.nextPage > 0) fetch(current.query, current.nextPage)
    }

    private fun fetch(term: String, page: Int) {
        _ui.update { it.copy(loading = true, failed = false) }
        request = viewModelScope.launch {
            try {
                if (page == 1) Settings.rememberSearch(term)
                val found = MuseaCore.search { it.searchVideos(term, page) }
                _ui.update { state ->
                    state.copy(results = (state.results + found.items.map { it.toVideo() }).distinctBy { it.bvid },
                        loading = false, nextPage = if (found.hasMore) page + 1 else 0)
                }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _ui.update { it.copy(loading = false, failed = true) }
            }
        }
    }

    fun clear() = submit("")

    fun clearHistory() {
        viewModelScope.launch { Settings.clearHistory() }
    }
}

@Composable
fun SearchScreen(vm: SearchViewModel = viewModel()) {
    val ui by vm.ui.collectAsStateWithLifecycle()
    val history by vm.history.collectAsStateWithLifecycle()
    val home: app.musea.player.ui.home.HomeViewModel = androidx.lifecycle.viewmodel.compose.viewModel()
    val recommendations by home.ui.collectAsStateWithLifecycle()
    val suggestions = recommendations.artists.take(3).map { it.name }
    val casual = recommendations.picks
    val actions = LocalActions.current
    val player = LocalPlayerState.current
    var text by remember(ui.query) { mutableStateOf(ui.query) }

    Column(Modifier.fillMaxSize()) {
        SearchBox(
            value = text,
            onValueChange = { text = it },
            onSubmit = { vm.submit(text) },
            onClear = { text = ""; vm.clear() },
            modifier = Modifier.padding(top = 8.dp, start = 20.dp, end = 20.dp),
        )
        LazyColumn(
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(top = 4.dp, bottom = 16.dp),
        ) {
            if (ui.searched) {
                if (ui.loading && ui.results.isEmpty()) {
                    item { Text("搜索中…", style = textStyle(13, 400, color = Ink.Sub), modifier = Modifier.padding(20.dp)) }
                } else if (ui.failed && ui.results.isEmpty()) {
                    item {
                        StateCard(MuseaIcons.Repeat, "搜索失败", "请检查网络连接后重试。", "重新搜索", { vm.submit(ui.query) })
                    }
                } else if (ui.results.isEmpty()) {
                    item {
                        StateCard(MuseaIcons.Search, "没有匹配的结果", "试试其他关键词或 BV 号。", "清空搜索", vm::clear)
                    }
                } else {
                    items(ui.results.size, key = { ui.results[it].bvid }) { index ->
                        val video = ui.results[index]
                        VideoRow(
                            cover = video.cover,
                            title = video.title,
                            subtitle = video.upLine,
                            onClick = { actions.play(video) },
                            active = player.now.track?.bvid == video.bvid,
                            modifier = Modifier.padding(horizontal = 20.dp),
                            trailing = { MoreButton { actions.openSheet(Sheet.Parts(video.bvid)) } },
                        )
                    }
                    if (ui.nextPage > 0) item {
                        Text(if (ui.loading) "正在加载…" else if (ui.failed) "重试" else "加载更多",
                            modifier = Modifier.fillMaxWidth().plainClickable(onClick = vm::more).padding(20.dp), color = Ink.Sub)
                    }
                }
            } else {
                item {
                    Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text("搜索历史", style = textStyle(14, 600, color = Ink.Text), modifier = Modifier.weight(1f))
                        if (history.isNotEmpty()) {
                            Text(
                                "清空历史",
                                style = textStyle(13, 500, color = Ink.Text),
                                modifier = Modifier.plainClickable(onClick = vm::clearHistory).padding(horizontal = 8.dp, vertical = 8.dp),
                            )
                        }
                    }
                }
                item {
                    Chips(if (history.isEmpty()) listOf("暂无搜索历史") else history, enabled = history.isNotEmpty()) {
                        text = it
                        vm.submit(it)
                    }
                }
                if (suggestions.isNotEmpty()) {
                    item {
                        Text("精选搜索", style = textStyle(14, 600, color = Ink.Text), modifier = Modifier.padding(start = 20.dp, top = 18.dp, bottom = 2.dp))
                    }
                    item { Chips(suggestions) { text = it; vm.submit(it) } }
                }
                if (casual.isNotEmpty()) {
                    item {
                        Text(
                            "随便听听",
                            style = textStyle(18, 650, spacing = -0.35f, color = Ink.Text),
                            modifier = Modifier.padding(start = 20.dp, top = 22.dp, bottom = 12.dp),
                        )
                    }
                    items(casual.size, key = { "casual:${casual[it].bvid}" }) { index ->
                        val video = casual[index]
                        VideoRow(
                            cover = video.cover,
                            title = video.title,
                            subtitle = video.upLine,
                            onClick = { actions.play(video) },
                            active = player.now.track?.bvid == video.bvid,
                            modifier = Modifier.padding(horizontal = 20.dp),
                            trailing = { MoreButton { actions.openSheet(Sheet.Parts(video.bvid)) } },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun SearchBox(value: String, onValueChange: (String) -> Unit, onSubmit: () -> Unit, onClear: () -> Unit, modifier: Modifier = Modifier) {
    val palette = LocalPalette.current
    Row(
        modifier
            .fillMaxWidth()
            .height(52.dp)
            .shadow(1.dp, RoundedCornerShape(15.dp), clip = true)
            .background(Color.White)
            .padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
            if (value.isEmpty()) {
                Text("歌名、UP 主、BV 号或视频链接", style = textStyle(14, 400, color = Ink.Text.copy(alpha = 0.4f)), maxLines = 1)
            }
            BasicTextField(
                value = value,
                onValueChange = onValueChange,
                singleLine = true,
                textStyle = TextStyle(fontSize = 14.sp, color = Ink.Text),
                cursorBrush = SolidColor(palette.deep),
                keyboardOptions = KeyboardOptions(imeAction = androidx.compose.ui.text.input.ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { onSubmit() }),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        if (value.isNotEmpty()) {
            GlyphBtn(MuseaIcons.Close, Ink.Sub, iconSize = 18.dp, width = 36.dp, onClick = onClear)
        }
    }
}

@Composable
private fun Chips(labels: List<String>, enabled: Boolean = true, onPick: (String) -> Unit) {
    val palette = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 20.dp).padding(top = 9.dp, bottom = 9.dp),
        horizontalArrangement = Arrangement.spacedBy(7.dp),
    ) {
        labels.take(4).forEach { label ->
            Box(
                Modifier
                    .heightIn(min = 36.dp)
                    .shadow(1.dp, RoundedCornerShape(12.dp), clip = true)
                    .background(Color.White)
                    .then(if (enabled) Modifier.plainClickable { onPick(label) } else Modifier)
                    .padding(horizontal = 11.dp, vertical = 8.dp),
            ) {
                Text(label, style = textStyle(13, 400, color = if (enabled) palette.deep else Ink.Sub), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}
