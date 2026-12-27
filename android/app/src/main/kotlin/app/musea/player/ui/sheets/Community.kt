package app.musea.player.ui.sheets

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.ui.graphics.asImageBitmap
import app.musea.player.core.providerName
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import app.musea.player.core.MuseaCore
import app.musea.player.core.userText
import app.musea.player.ui.*
import app.musea.player.ui.components.*
import app.musea.player.ui.theme.Ink
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import musea.core.Reply

@Composable
internal fun LoginSheet(provider: String = "bilibili") {
    val platform = providerName(provider)
    val dismiss = LocalDismissSheet.current
    val actions = LocalActions.current
    val profiles by MuseaCore.profiles.collectAsState()
    val account = profiles[provider] ?: MuseaCore.Account()
    val engine = app.musea.player.ui.LocalEngine.current
    val name = account.name
    val notice by MuseaCore.accountNotice.collectAsState()
    val scope = rememberCoroutineScope()
    var attempt by remember { mutableLongStateOf(0L) }
    var qr by remember { mutableStateOf<Bitmap?>(null) }
    var hint by remember { mutableStateOf("请使用$platform App 扫码确认") }
    LaunchedEffect(attempt) {
        if (attempt == 0L) return@LaunchedEffect
        val id = attempt
        try {
            qr = null
            hint = "正在生成二维码…"
            qr = MuseaCore.search { client ->
                if (provider == "bilibili") {
                    val code = client.loginCode(id)
                    val side = code.size + 8
                    val pixels = IntArray(side * side) { android.graphics.Color.WHITE }
                    code.cells.forEachIndexed { i, cell ->
                        if (cell.toInt() != 0) pixels[(4 + i / code.size) * side + 4 + i % code.size] = android.graphics.Color.BLACK
                    }
                    Bitmap.createBitmap(pixels, side, side, Bitmap.Config.ARGB_8888)
                } else {
                    val bytes = Base64.decode(client.musicLogin(provider, id).substringAfter(','), Base64.DEFAULT)
                    requireNotNull(BitmapFactory.decodeByteArray(bytes, 0, bytes.size))
                }
            }
            hint = "请用$platform App 扫码"
            while (true) {
                // QQ 的 status 已阻塞等待 WebSocket 事件，尽快订阅并消费授权结果。
                if (provider != "qqmusic") delay(2000)
                when (MuseaCore.search { if (provider == "bilibili") it.pollLogin(id) else it.musicPoll(id) }) {
                    "scanned" -> hint = "请在$platform App 确认登录"
                    "expired" -> { hint = "二维码已过期"; break }
                    "confirmed" -> {
                        MuseaCore.confirmLogin(id, provider)
                        break
                    }
                }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            hint = e.userText()
        } finally {
            if (attempt == id) qr = null
            withContext(NonCancellable) { runCatching { MuseaCore.search { it.cancelLogin(id) } } }
            if (attempt == id) attempt = 0
        }
    }
    MuseaSheet(dismiss) {
        SheetHeader("$platform · 账号")
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            qr?.let { bitmap ->
                Image(bitmap.asImageBitmap(), "扫码登录", Modifier.size(220.dp).background(Color.White),
                    filterQuality = androidx.compose.ui.graphics.FilterQuality.None)
                val context = androidx.compose.ui.platform.LocalContext.current
                if (android.os.Build.VERSION.SDK_INT >= 29) ActionPill("保存二维码到相册") {
                    scope.launch {
                        val ok = withContext(kotlinx.coroutines.Dispatchers.IO) { saveLoginImage(context, bitmap) }
                        actions.toast(if (ok) "已保存，请登录后删除二维码" else "保存失败")
                    }
                }
            }
            if (name.isNotBlank()) {
                AccountAvatar(account, 68.dp)
                Spacer(Modifier.height(12.dp))
            }
            Text(name.ifBlank { hint }, style = textStyle(if (name.isBlank()) 16 else 20, 600, 1.35f, color = Ink.Text),
                textAlign = androidx.compose.ui.text.style.TextAlign.Center)
            Text(notice.ifBlank { if (name.isNotBlank()) "登录状态加密保存在此设备" else "登录成功后将加密保存到此设备" }, style = textStyle(12, color = Ink.Sub), modifier = Modifier.padding(vertical = 12.dp))
            if (name.isNotEmpty()) ActionPill("退出登录") {
                scope.launch {
                    try {
                        val current = engine.state.value.now.session
                        val progress = engine.audioPosition()
                        if (engine.state.value.now.track?.provider == provider && current != 0L) MuseaCore.library { it.setProgress(current, progress) }
                        MuseaCore.signOut(provider)
                        dismiss()
                    } catch (e: Exception) {
                        if (e is CancellationException) throw e
                        actions.toast(e.userText())
                    }
                }
            } else ActionPill(if (attempt == 0L) "扫码登录" else "刷新二维码", true) { attempt = android.os.SystemClock.elapsedRealtime() }
        }
    }
}

@androidx.annotation.RequiresApi(29)
private fun saveLoginImage(context: android.content.Context, bitmap: Bitmap): Boolean {
    val resolver = context.contentResolver
    val values = android.content.ContentValues().apply {
        put("mime_type", "image/png")
        put("_display_name", "Musea-login-" + System.currentTimeMillis() + ".png")
        put("is_pending", 1)
    }
    return runCatching {
        val uri = resolver.insert(android.provider.MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values) ?: return false
        try {
            val image = Bitmap.createScaledBitmap(bitmap, 800, 800, false)
            check(resolver.openOutputStream(uri)?.use { image.compress(Bitmap.CompressFormat.PNG, 100, it) } == true)
            values.clear()
            values.put("is_pending", 0)
            check(resolver.update(uri, values, null, null) > 0)
            true
        } catch (e: Exception) {
            resolver.delete(uri, null, null)
            throw e
        }
    }.getOrDefault(false)
}

@Composable
internal fun VideoChoices(sheet: Sheet.Videos) {
    val dismiss = LocalDismissSheet.current
    val engine = LocalEngine.current
    val provider = sheet.key.substringBefore(':')
    var rows by remember(sheet.key) { mutableStateOf<List<musea.core.SearchItem>?>(null) }
    var error by remember(sheet.key) { mutableStateOf("") }
    LaunchedEffect(sheet.key) {
        try {
            rows = MuseaCore.catalog { it.searchVideosByProvider(provider, sheet.query.trim().take(110)) }.filterNot { it.key == sheet.key }
        } catch (e: Exception) {
            if (e is CancellationException) throw e
            error = e.userText()
        }
    }
    MuseaSheet(dismiss) {
        SheetHeader(providerName(provider) + " · 相关视频")
        Text("选择后播放视频版本，使用视频原声", Modifier.padding(horizontal=20.dp), style=textStyle(13,color=Ink.Sub))
        when {
            error.isNotEmpty() || rows?.isEmpty()==true -> Text(error.ifBlank { "暂无相关视频" },Modifier.padding(20.dp))
            rows==null -> LoadingRows()
            else -> LazyColumn(Modifier.heightIn(max=460.dp)) {
                items(rows.orEmpty(),key={it.key}) { item ->
                    VideoRow(item.cover,item.title,item.author+"  "+item.duration, {
                        dismiss()
                        engine.playTracks(listOf(item))
                    },Modifier.padding(horizontal=20.dp))
                }
            }
        }
    }
}

@Composable
internal fun CommentsSheet(bvid: String) {
    val dismiss = LocalDismissSheet.current
    val actions = LocalActions.current
    val account by MuseaCore.account.collectAsState()
    var parent by remember(bvid) { mutableStateOf<Reply?>(null) }
    fun back() { if (parent == null) dismiss() else parent = null }
    MuseaSheet(::back) {
        SheetHeader(if (parent == null) "评论" else "回复") {
            if (parent != null) ActionPill("返回评论") { parent = null }
            else if (account.name.isBlank()) ActionPill("登录 B 站") { actions.openSheet(Sheet.Login) }
        }
        key(bvid, parent?.id, account) {
            var rows by remember { mutableStateOf(listOfNotNull(parent)) }
            var page by remember { mutableIntStateOf(1) }
            var next by remember { mutableIntStateOf(0) }
            var retry by remember { mutableIntStateOf(0) }
            var error by remember { mutableStateOf("") }
            var loading by remember { mutableStateOf(true) }
            LaunchedEffect(page, retry) {
                loading = true
                error = ""
                try {
                    val root = parent?.id?.toLong() ?: 0L
                    val result = MuseaCore.search { it.comments(bvid, page, root) }
                    rows = (rows + result.items).distinctBy { it.id }
                    next = result.next
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    error = e.userText()
                } finally { loading = false }
            }
            LazyColumn(Modifier.heightIn(max = 530.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
                items(rows, key = { it.id }) { row ->
                    Row {
                        Cover(row.avatar, Modifier.size(34.dp), shape = CircleShape)
                        Column(Modifier.padding(start = 12.dp)) {
                            Text(row.author + if (row.byUploader) " · UP 主" else "", style = textStyle(12, 600, color = Ink.Sub))
                            Text(row.text, style = textStyle(15, 400, 1.55f, color = Ink.Text), modifier = Modifier.padding(vertical = 5.dp))
                            Text("${row.likes} 赞    ${row.replies} 回复", style = textStyle(12, color = Ink.Sub),
                                modifier = Modifier.plainClickable(enabled = parent == null && row.replies > 0) { parent = row }.padding(vertical = 4.dp))
                        }
                    }
                }
                item {
                    when {
                        loading -> LoadingRows(2)
                        error.isNotEmpty() -> { Text(error, color = Ink.Sub); ActionPill("重试") { retry++ } }
                        rows.isEmpty() -> Text("还没有评论", color = Ink.Sub)
                        next > page -> ActionPill("加载更多") { page = next }
                    }
                }
            }
        }
    }
}
