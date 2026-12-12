package app.musea.player.ui.sheets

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
import musea.core.LoginCode
import musea.core.Reply

@Composable
internal fun LoginSheet() {
    val dismiss = LocalDismissSheet.current
    val actions = LocalActions.current
    val account by MuseaCore.account.collectAsState()
    val name = account.name
    val notice by MuseaCore.accountNotice.collectAsState()
    val scope = rememberCoroutineScope()
    var attempt by remember { mutableLongStateOf(0L) }
    var qr by remember { mutableStateOf<LoginCode?>(null) }
    var hint by remember { mutableStateOf("使用另一台设备上的哔哩哔哩扫码") }
    LaunchedEffect(attempt) {
        if (attempt == 0L) return@LaunchedEffect
        val id = attempt
        try {
            hint = "正在生成二维码…"
            qr = MuseaCore.search { it.loginCode(id) }
            hint = "请用哔哩哔哩扫码"
            while (true) {
                delay(2000)
                when (MuseaCore.search { it.pollLogin(id) }) {
                    "scanned" -> hint = "请在哔哩哔哩确认登录"
                    "expired" -> { hint = "二维码已过期"; break }
                    "confirmed" -> {
                        MuseaCore.confirmLogin(id)
                        break
                    }
                }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            hint = e.userText()
        } finally {
            qr = null
            withContext(NonCancellable) { runCatching { MuseaCore.search { it.cancelLogin(id) } } }
            attempt = 0
        }
    }
    MuseaSheet(dismiss) {
        SheetHeader("B 站账号")
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            qr?.let { code ->
                Canvas(Modifier.size(204.dp).background(Color.White).padding(16.dp)) {
                    val step = size.width / code.size
                    code.cells.forEachIndexed { i, cell ->
                        if (cell.toInt() != 0) drawRect(Color.Black,
                            Offset(i % code.size * step, i / code.size * step), Size(step + 0.5f, step + 0.5f))
                    }
                }
            }
            if (name.isNotBlank()) {
                AccountAvatar(account, 68.dp)
                Spacer(Modifier.height(12.dp))
            }
            Text(name.ifBlank { hint }, style = textStyle(if (name.isBlank()) 16 else 20, 600, 1.35f, color = Ink.Text),
                textAlign = androidx.compose.ui.text.style.TextAlign.Center)
            Text(notice.ifBlank { "登录状态加密保存在此设备" }, style = textStyle(12, color = Ink.Sub), modifier = Modifier.padding(vertical = 12.dp))
            if (name.isNotEmpty()) ActionPill("退出登录") {
                scope.launch {
                    try {
                        MuseaCore.signOut()
                        dismiss()
                    } catch (e: Exception) {
                        if (e is CancellationException) throw e
                        actions.toast(e.userText())
                    }
                }
            } else if (attempt == 0L) ActionPill("扫码登录", true) { attempt = android.os.SystemClock.elapsedRealtime() }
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
                        loading -> Text("正在加载…", color = Ink.Sub)
                        error.isNotEmpty() -> { Text(error, color = Ink.Sub); ActionPill("重试") { retry++ } }
                        rows.isEmpty() -> Text("还没有评论", color = Ink.Sub)
                        next > page -> ActionPill("加载更多") { page = next }
                    }
                }
            }
        }
    }
}
