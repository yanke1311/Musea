package app.musea.player.ui.sheets

import android.graphics.Bitmap
import android.content.Intent
import androidx.core.net.toUri
import androidx.compose.foundation.Image
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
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
    val context = androidx.compose.ui.platform.LocalContext.current
    val activity = androidx.activity.compose.LocalActivity.current
    val login = androidx.lifecycle.viewmodel.compose.viewModel<LoginViewModel>(key = "login-$provider")
    val qr = login.qr
    val netease = provider == "netease"
    var saving by remember { mutableStateOf(false) }
    val hint = login.hint.ifBlank {
        if (netease) "请使用网易云音乐「扫一扫」识别二维码并确认登录"
        else if (provider == "bilibili") "请使用哔哩哔哩 App 扫码确认"
        else "本机打开授权页，或使用另一台设备扫码"
    }
    androidx.lifecycle.compose.LifecycleResumeEffect(login) {
        login.resumed.value = true
        onPauseOrDispose { login.resumed.value = false }
    }
    DisposableEffect(login) {
        onDispose { if (activity?.isChangingConfigurations != true) login.close() }
    }
    fun openAuthorization(preferApp: Boolean) {
        val uri = login.link?.toUri() ?: return
        val intent = Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE)
            .addFlags(Intent.FLAG_ACTIVITY_EXCLUDE_FROM_RECENTS)
        val app = "com.tencent.qqmusic"
        if (preferApp && runCatching { context.startActivity(Intent(intent).setPackage(app)) }.isSuccess) {
            return
        }
        if (runCatching { context.startActivity(intent) }.isFailure) {
            login.openFailed()
        }
    }
    LaunchedEffect(login.handoff) {
        if (login.handoff) {
            login.handoff = false
            openAuthorization(true)
        }
    }
    MuseaSheet(dismiss) {
        SheetHeader("$platform · 账号")
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) {
            qr?.let { bitmap ->
                Image(bitmap.asImageBitmap(), "扫码登录", Modifier.size(220.dp).background(Color.White),
                    filterQuality = androidx.compose.ui.graphics.FilterQuality.None)
                if (android.os.Build.VERSION.SDK_INT >= 29) {
                    if (netease) {
                        Text("本机登录请用网易云扫一扫从相册选图，确认后返回。登录后请删除二维码。",
                            Modifier.padding(horizontal = 24.dp, vertical = 8.dp),
                            style = textStyle(13, color = Ink.Sub))
                    }
                    val label = if (netease) "保存二维码并打开网易云" else "保存二维码到相册"
                    ActionPill(if (saving) "正在保存…" else label, netease) {
                        if (!saving) scope.launch {
                            saving = true
                            try {
                                val ok = withContext(kotlinx.coroutines.Dispatchers.IO) { saveLoginImage(context, bitmap) }
                                if (bitmap !== login.qr) return@launch
                                if (netease) {
                                    val opened = ok && runCatching {
                                        val intent = context.packageManager.getLaunchIntentForPackage("com.netease.cloudmusic")
                                        context.startActivity(requireNotNull(intent))
                                    }.isSuccess
                                    login.albumResult(ok, opened)
                                } else actions.toast(if (ok) "已保存，请登录后删除二维码" else "保存失败")
                            } finally {
                                saving = false
                            }
                        }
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
            } else Row(horizontalArrangement = Arrangement.Center) {
                if (provider == "qqmusic" && !login.busy) {
                    ActionPill("打开 QQ 音乐", true) { login.start(provider, true) }
                }
                if (provider == "qqmusic" && login.link != null) {
                    ActionPill("打开授权页", true) { openAuthorization(false) }
                }
                if (!login.busy || qr != null) {
                    ActionPill(if (qr == null) "扫码登录" else "刷新二维码", provider != "qqmusic" && qr == null) {
                        login.start(provider, false)
                    }
                }
            }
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
