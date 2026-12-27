package app.musea.player.ui.sheets

import android.content.Intent
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import app.musea.player.core.MuseaCore
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import app.musea.player.core.Episode
import app.musea.player.core.Settings
import app.musea.player.core.label
import app.musea.player.core.partUrl
import app.musea.player.ui.LocalActions
import app.musea.player.ui.LocalDismissSheet
import app.musea.player.ui.LocalEngine
import app.musea.player.ui.LocalPrefs
import app.musea.player.ui.LocalPlayerState
import app.musea.player.ui.Sheet
import app.musea.player.ui.Tab
import app.musea.player.ui.components.Cover
import app.musea.player.ui.components.GlyphBtn
import app.musea.player.ui.components.MuseaSheet
import app.musea.player.ui.components.SheetHeader
import app.musea.player.ui.components.StateCard
import app.musea.player.ui.components.TrackRow
import app.musea.player.ui.components.plainClickable
import app.musea.player.ui.components.textStyle
import app.musea.player.ui.theme.Ink
import app.musea.player.ui.theme.LocalPalette
import app.musea.player.ui.theme.MuseaIcons
import app.musea.player.ui.theme.PaletteFamily
import app.musea.player.ui.theme.PaletteFamilies
import app.musea.player.ui.theme.formatClock
import kotlinx.coroutines.launch
import musea.core.PlayOrder

// 抽屉里的列表都给定高上限、自己滚动。底部抽屉本身也在滚动，
// 再套一层不定高的滚动容器会让内容高度失控。

@Composable
fun AppSheet(sheet: Sheet) {
    when (sheet) {
        Sheet.Queue -> QueueSheet()
        is Sheet.Parts -> PartsSheet(sheet.bvid)
        Sheet.Palette -> MuseaSheet(LocalDismissSheet.current) { PaletteSheet() }
        Sheet.Settings -> MuseaSheet(LocalDismissSheet.current) { SettingsSheet() }
        Sheet.Update -> MuseaSheet(LocalDismissSheet.current) { UpdateSheet() }
        Sheet.Login -> LoginSheet()
        is Sheet.PlatformLogin -> androidx.compose.runtime.key(sheet.provider) { LoginSheet(sheet.provider) }
        is Sheet.Videos -> VideoChoices(sheet)
        is Sheet.Comments -> CommentsSheet(sheet.bvid)
    }
}

@Composable
private fun QueueSheet() {
    val state = LocalPlayerState.current
    val engine = LocalEngine.current
    val actions = LocalActions.current
    val dismiss = LocalDismissSheet.current

    MuseaSheet(dismiss) {
        SheetHeader("播放队列", trailing = { Text("${state.queue.size} 首", style = textStyle(12, 400, color = Ink.Sub)) })
        if (state.duplicates > 0)
            ActionPill("移除重复曲目") { engine.deduplicate() }
        if (state.queue.isEmpty()) {
            StateCard(MuseaIcons.Queue, "队列是空的", "去首页挑一个视频，或搜索想听的歌。", "去首页看看", onAction = {
                dismiss()
                actions.openTab(Tab.HOME)
            })
        } else {
            LazyColumn(Modifier.heightIn(max = 460.dp), contentPadding = PaddingValues(bottom = 6.dp)) {
                items(state.queue.size, key = { state.queue[it].entryId }) { index ->
                    val entry = state.queue[index]
                    TrackRow(
                        track = entry.track,
                        active = entry.entryId == state.now.track?.entryId,
                        onClick = {
                            dismiss()
                            engine.playEntry(entry.entryId)
                        },
                        trailing = {
                            GlyphBtn(MuseaIcons.Close, Ink.RowAction, iconSize = 18.dp, width = 36.dp) { engine.removeEntry(entry.entryId) }
                        },
                    )
                }
            }
        }
    }
}

@Composable
private fun PartsSheet(bvid: String) {
    val engine = LocalEngine.current
    val state = LocalPlayerState.current
    val dismiss = LocalDismissSheet.current
    val context = LocalContext.current
    var episode by remember(bvid) { mutableStateOf<Episode?>(null) }
    var failed by remember(bvid) { mutableStateOf(false) }
    var attempt by remember(bvid) { mutableIntStateOf(0) }

    LaunchedEffect(bvid, attempt) {
        failed = false
        runCatching { engine.episode(bvid) }.onSuccess { episode = it }.onFailure { failed = true }
    }

    MuseaSheet(dismiss) {
        val current = episode
        when {
            current == null && failed -> StateCard(MuseaIcons.Repeat, "加载失败", "拿不到这个视频的分 P 信息，请检查网络后重试。", "重新加载", onAction = { attempt++ })
            current == null -> app.musea.player.ui.components.LoadingRows(4)
            else -> {
                Row(Modifier.fillMaxWidth().padding(bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                    Cover(current.cover, Modifier.size(46.dp), shape = RoundedCornerShape(10.dp))
                    Column(Modifier.weight(1f).padding(start = 12.dp)) {
                        Text(current.title, style = textStyle(17, 600, 1.55f, color = Ink.Text), maxLines = 6, overflow = TextOverflow.Ellipsis)
                        Text(
                            listOf("UP · ${current.up}", if (current.multiple) "${current.parts.size} 个分 P" else "单个视频").joinToString("　·　"),
                            style = textStyle(12, 400, color = Ink.Sub),
                            modifier = Modifier.padding(top = 4.dp),
                        )
                    }
                }
                if (current.multiple) {
                    val list = androidx.compose.foundation.lazy.rememberLazyListState()
                    val scope = rememberCoroutineScope()
                    val activeIndex = current.parts.indexOfFirst { it.cid == state.now.track?.cid }
                    Row(Modifier.padding(vertical = 8.dp)) {
                        ActionPill("播放全部", primary = true) { dismiss(); engine.playVideo(bvid) }
                        ActionPill("全部入队") { dismiss(); engine.appendAll(bvid) }
                        if (activeIndex >= 0) ActionPill("定位当前") {
                            scope.launch { list.animateScrollToItem(activeIndex) }
                        }
                    }
                    LazyColumn(state = list, modifier = Modifier.heightIn(max = 400.dp), contentPadding = PaddingValues(bottom = 6.dp)) {
                        items(current.parts.size, key = { current.parts[it].cid }) { index ->
                            val part = current.parts[index]
                            val palette = LocalPalette.current
                            val active = state.now.track?.let { it.bvid == bvid && it.cid == part.cid } == true
                            Row(
                                Modifier
                                    .fillMaxWidth()
                                    .heightIn(min = 52.dp)
                                    .clip(RoundedCornerShape(12.dp))
                                    .background(if (active) palette.tint else Color.Transparent)
                                    .plainClickable {
                                        dismiss()
                                        engine.playVideo(bvid.partUrl(part.index))
                                    }
                                    .padding(horizontal = 10.dp, vertical = 12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text("P${part.index}", style = textStyle(12, 500, color = if (active) palette.deep else Ink.Sub))
                                Text(
                                    part.name,
                                    style = textStyle(14, 500, color = if (active) palette.deep else Ink.Text),
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f).padding(start = 15.dp),
                                )
                                if (part.durationSecs > 0) {
                                    Text(formatClock(part.durationSecs.toLong()), style = textStyle(12, 400, color = Ink.Sub), modifier = Modifier.padding(start = 10.dp))
                                }
                            }
                        }
                    }
                } else {
                    Row(Modifier.padding(top = 4.dp)) {
                        ActionPill("播放", primary = true) {
                            dismiss()
                            engine.playVideo(bvid)
                        }
                        ActionPill("加入队列") {
                            engine.append(bvid)
                            dismiss()
                        }
                        ActionPill("在 B 站查看") {
                            context.startActivity(Intent(Intent.ACTION_VIEW, bvid.partUrl().toUri()))
                        }
                    }
                }
            }
        }
    }
}

@Composable
internal fun ActionPill(label: String, primary: Boolean = false, onClick: () -> Unit) {
    val palette = LocalPalette.current
    Text(
        label,
        style = textStyle(13, if (primary) 600 else 400, color = if (primary) Color.White else palette.deep),
        modifier = Modifier
            .padding(end = 7.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(if (primary) palette.deep else Color.White)
            .plainClickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 9.dp),
    )
}

@Composable
private fun PaletteSheet() {
    val prefs = LocalPrefs.current
    val scope = rememberCoroutineScope()
    // 默认展开当前色系，其余收起，一行只占 57dp。
    var expanded by remember { mutableIntStateOf(prefs.family) }

    LazyColumn(Modifier.heightIn(max = 540.dp), contentPadding = PaddingValues(bottom = 6.dp)) {
        item(key = "head") {
            SheetHeader(
                "主题配色",
                trailing = {
                    Text(
                        "恢复薄荷",
                        style = textStyle(12, 400, color = Ink.Text),
                        modifier = Modifier.plainClickable { scope.launch { expanded = 0; Settings.setPalette(0, 2) } }.padding(8.dp),
                    )
                },
            )
        }
        PaletteFamilies.forEachIndexed { index, family ->
            item(key = "family-$index") {
                val chosen = prefs.family == index
                Column(
                    Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(15.dp))
                        .background(Color.White)
                        .animateContentSize(androidx.compose.animation.core.tween(if (prefs.reduceMotion) 0 else 240)),
                ) {
                    Row(
                        Modifier.fillMaxWidth().height(50.dp).plainClickable { expanded = if (expanded == index) -1 else index }.padding(horizontal = 14.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(family.name + if (chosen) " ✓" else "", style = textStyle(13, 550, color = Ink.Text), modifier = Modifier.weight(1f))
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            family.colors.forEach { color -> Box(Modifier.size(18.dp).clip(CircleShape).background(color)) }
                        }
                        Icon(
                            MuseaIcons.Down,
                            null,
                            tint = Ink.Text.copy(alpha = 0.6f),
                            modifier = Modifier
                                .padding(start = 8.dp)
                                .size(17.dp)
                                .graphicsLayer { rotationZ = if (expanded == index) 180f else 0f },
                        )
                    }
                    if (expanded == index) {
                        TonePicker(family, index, prefs.family == index, prefs.tone)
                    }
                }
                Spacer(Modifier.height(7.dp))
            }
        }
    }
}

/** 展开的色阶：六个色块一排，选中的外面一圈强调色描边。 */
@Composable
private fun TonePicker(family: PaletteFamily, familyIndex: Int, chosen: Boolean, tone: Int) {
    val palette = LocalPalette.current
    val scope = rememberCoroutineScope()
    Row(
        Modifier.fillMaxWidth().padding(start = 9.dp, end = 9.dp, top = 3.dp, bottom = 17.dp),
        horizontalArrangement = Arrangement.spacedBy(9.dp),
    ) {
        family.colors.forEachIndexed { level, color ->
            val selected = chosen && tone == level
            Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                Box(Modifier.border(2.dp, if (selected) palette.accent else Color.Transparent, RoundedCornerShape(14.dp)).padding(2.dp)) {
                    Box(
                        Modifier.size(36.dp).clip(RoundedCornerShape(12.dp)).background(color)
                            .plainClickable { scope.launch { Settings.setPalette(familyIndex, level) } },
                        contentAlignment = Alignment.Center,
                    ) {
                        if (selected) Text("✓", style = textStyle(17, 700, color = Color.White))
                    }
                }
                Text("${(level + 1) * 100}", style = textStyle(10, 400, color = Ink.Text), modifier = Modifier.padding(top = 9.dp))
            }
        }
    }
}

private val SleepOptions = listOf(0, 15, 30, 60)

@Composable
private fun SettingsSheet() {
    val context = LocalContext.current.applicationContext
    val prefs = LocalPrefs.current
    val state = LocalPlayerState.current
    val engine = LocalEngine.current
    val scope = rememberCoroutineScope()

    val providers by MuseaCore.providers.collectAsState()
    val profiles by MuseaCore.profiles.collectAsState()
    val preferred by MuseaCore.preferred.collectAsState()
    val playableOnly by MuseaCore.playableOnly.collectAsState()
    val mode by MuseaCore.curatedMode.collectAsState()
    val actions = LocalActions.current
    LazyColumn(Modifier.heightIn(max = 520.dp), contentPadding = PaddingValues(bottom = 6.dp)) {
        item(key = "head") { SheetHeader("设置") }
        item { GroupLabel("音源插件与账号") }
        providers.forEach { plugin ->
            item(key = plugin.id) {
                SettingRow(plugin.name, listOf("停用", "启用"), if (plugin.enabled) 1 else 0) {
                    engine.enableProvider(plugin.id, it == 1)
                }
                if (plugin.enabled) {
                    val name = profiles[plugin.id]?.name
                    Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(if (plugin.signedIn) listOfNotNull(name ?: plugin.name, profiles[plugin.id]?.membership?.takeIf { it.isNotBlank() }, "账号管理 ›").joinToString(" · ") else "登录 ›",
                            style = textStyle(13, 500, color = LocalPalette.current.deep),
                            modifier = Modifier.weight(1f).plainClickable { actions.openSheet(Sheet.PlatformLogin(plugin.id)) }.padding(vertical = 12.dp))
                        if (plugin.signedIn) Text(if (plugin.id == preferred) "主显示账号" else "设为主显示",
                            style = textStyle(12, color = Ink.Sub),
                            modifier = Modifier.plainClickable { scope.launch { MuseaCore.prefer(plugin.id) } }.padding(vertical = 10.dp))
                    }
                }
            }
        }
        item {
            val modes = listOf("light", "fallback", "off")
            SettingRow("内置精品", listOf("少量", "补缺", "关闭"), modes.indexOf(mode).coerceAtLeast(0)) { engine.setCuratedMode(modes[it]) }
        }

        item(key = "g-play") { GroupLabel("播放") }
        item(key = "playable") {
            SettingRow("仅显示可完整播放的歌曲", listOf("关闭", "开启"), if (playableOnly) 1 else 0) {
                engine.setPlayableOnly(it == 1)
            }
        }
        item(key = "order") {
            SettingRow("播放顺序", PlayOrder.entries.map { it.label }, state.playOrder.ordinal) { engine.setPlayOrder(PlayOrder.entries[it]) }
        }
        item(key = "sleep") {
            SettingRow("睡眠定时", listOf("关闭", "15 分", "30 分", "60 分"), SleepOptions.indexOf(state.sleepMinutes)) {
                engine.setSleepTimer(SleepOptions[it])
            }
        }

        item(key = "g-lyric") { GroupLabel("歌词与字幕") }
        item { SettingRow("B 站 AI / CC 字幕", listOf("关闭","开启"), if(prefs.subtitles) 1 else 0) { scope.launch { Settings.setSubtitles(it==1) } } }
        item { SettingRow("显示译文", listOf("关闭","开启"), if(prefs.translations) 1 else 0) { scope.launch { Settings.setTranslations(it==1) } } }
        item(key = "lyric-size") {
            StepRow("歌词字号", "${prefs.lyricSize} px") { delta -> scope.launch { Settings.setLyricSize(prefs.lyricSize + delta) } }
        }
        item(key = "lyric-offset") {
            StepRow("时间偏移", (if (prefs.lyricOffset > 0) "+" else "") + "%.1f 秒".format(prefs.lyricOffset)) { delta ->
                scope.launch { Settings.setLyricOffset(prefs.lyricOffset + delta * 0.1f) }
            }
        }

        item(key = "g-ui") { GroupLabel("界面") }
        item(key = "radius") { SettingRow("封面圆角", listOf("小", "中", "大"), prefs.radius) { scope.launch { Settings.setRadius(it) } } }
        item(key = "dense") { SettingRow("曲目列表", listOf("舒展", "紧凑"), if (prefs.dense) 1 else 0) { scope.launch { Settings.setDense(it == 1) } } }
        item(key = "motion") { SettingRow("减少动效", listOf("关闭", "开启"), if (prefs.reduceMotion) 1 else 0) { scope.launch { Settings.setReduceMotion(it == 1) } } }

        item { GroupLabel("缓存") }
        item {
            Text("清理推荐和封面缓存", style = textStyle(14, 500, color = LocalPalette.current.deep),
                modifier = Modifier.fillMaxWidth().plainClickable {
                    scope.launch {
                        val ok = runCatching { MuseaCore.clearCache(context) }.isSuccess
                        actions.toast(if (ok) "缓存已清理，歌单与账号已保留" else "缓存清理失败")
                    }
                }.padding(horizontal = 20.dp, vertical = 14.dp))
        }
        item(key = "about") { GroupLabel("关于") }
        item(key = "updates") { UpdateRow() }
    }
}

@Composable
private fun GroupLabel(text: String) {
    val palette = LocalPalette.current
    Text(
        text,
        style = textStyle(12, 600, color = palette.deep),
        modifier = Modifier.padding(start = 4.dp, top = 13.dp, bottom = 8.dp),
    )
}

/** 一行设置：左边名称，右边几个可选项，选中的高亮。 */
@Composable
private fun SettingRow(title: String, options: List<String>, selected: Int, onSelect: (Int) -> Unit) {
    val palette = LocalPalette.current
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 54.dp)
            .clip(RoundedCornerShape(15.dp))
            .background(Color.White)
            .padding(start = 12.dp, end = 9.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(title, style = textStyle(13, 500, color = Ink.Text), modifier = Modifier.weight(1f))
        options.forEachIndexed { index, option ->
            val on = index == selected
            Text(
                option,
                style = textStyle(12, if (on) 700 else 400, color = if (on) palette.deep else Ink.Text),
                textAlign = TextAlign.Center,
                modifier = Modifier
                    .padding(horizontal = 1.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(if (on) palette.tint else Color.Transparent)
                    .plainClickable { onSelect(index) }
                    .padding(horizontal = 5.dp, vertical = 8.dp),
            )
        }
    }
}

/** 「− 当前值 ＋」这样的步进设置。 */
@Composable
private fun StepRow(title: String, value: String, onDelta: (Int) -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 54.dp)
            .clip(RoundedCornerShape(15.dp))
            .background(Color.White)
            .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(title, style = textStyle(13, 500, color = Ink.Text), modifier = Modifier.weight(1f))
        listOf("−" to -1, "＋" to 1).forEach { (glyph, delta) ->
            Text(
                glyph,
                style = textStyle(16, 500, color = Ink.Text),
                textAlign = TextAlign.Center,
                modifier = Modifier
                    .size(width = 34.dp, height = 34.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .plainClickable { onDelta(delta) }
                    .padding(top = 7.dp),
            )
        }
        Box(Modifier.width(64.dp), contentAlignment = Alignment.Center) {
            Text(value, style = textStyle(12, 400, color = Ink.Text))
        }
    }
}
