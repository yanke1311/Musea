package app.musea.player.ui.sheets

import android.content.Intent
import androidx.core.net.toUri
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import androidx.lifecycle.viewmodel.compose.viewModel
import app.musea.player.BuildConfig
import app.musea.player.ui.LocalActions
import app.musea.player.ui.Sheet
import app.musea.player.ui.components.SheetHeader
import app.musea.player.ui.components.textStyle
import app.musea.player.ui.theme.Ink
import app.musea.player.ui.theme.LocalPalette
import app.musea.player.ui.theme.MuseaIcons

@Composable
internal fun UpdateRow(vm: UpdateViewModel = viewModel()) {
    val actions = LocalActions.current
    val palette = LocalPalette.current
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(palette.tint).clickable {
        if (vm.phase == UpdatePhase.Idle || vm.phase == UpdatePhase.Failed) vm.check()
        actions.openSheet(Sheet.Update)
    }.padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(MuseaIcons.LogoMark, null, Modifier.size(32.dp), tint = palette.accent)
        Column(Modifier.padding(start = 10.dp).weight(1f)) {
            Text(if (vm.preview) "Musea 体验版" else "Musea", style = textStyle(16, 600, color = palette.deep))
            Text("v${BuildConfig.VERSION_NAME}", style = textStyle(12, 400, color = Ink.Sub))
        }
        val label = when (vm.phase) {
            UpdatePhase.Downloading -> "下载中 ${(vm.progress * 100).toInt()}%"
            UpdatePhase.Ready -> "立即安装"
            UpdatePhase.Checking -> "正在检查…"
            else -> if (vm.hasUpdate) "发现新版本" else "检查更新"
        }
        Text("$label  ›", style = textStyle(14, 600, color = palette.deep))
    }
}

@Composable
internal fun ColumnScope.UpdateSheet(vm: UpdateViewModel = viewModel()) {
    val context = LocalContext.current
    val browser = LocalUriHandler.current
    val actions = LocalActions.current
    val palette = LocalPalette.current
    val info = vm.info
    val newer = !info?.version.isNullOrEmpty()
    val downloading = vm.phase == UpdatePhase.Downloading
    val checking = vm.phase == UpdatePhase.Checking
    val browserOnly = newer && (vm.preview || info.size == 0uL)
    fun openPage() {
        runCatching { browser.openUri(vm.page) }.onFailure { actions.toast("未找到可用的浏览器") }
    }
    fun install() {
        runCatching {
            val uri = FileProvider.getUriForFile(context, "${context.packageName}.updates", vm.apk)
            context.startActivity(Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            })
        }.onFailure { vm.installFailed("无法启动安装，请检查安装权限或打开下载页。") }
    }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        if (vm.phase == UpdatePhase.Ready) {
            if (context.packageManager.canRequestPackageInstalls()) install()
            else vm.installFailed("请允许 Musea 安装应用，或在浏览器中下载。")
        }
    }
    val title = when {
        checking -> "正在检查更新"
        vm.phase == UpdatePhase.Failed -> "暂时无法检查更新"
        vm.phase == UpdatePhase.Ready -> "更新已就绪"
        newer -> "发现新版本"
        else -> "已是最新版本"
    }
    SheetHeader("软件更新")
    Column(Modifier.fillMaxWidth().weight(1f, fill = false).verticalScroll(rememberScrollState())) {
        Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp))
            .background(Brush.linearGradient(listOf(palette.tint, palette.accent.copy(alpha = .15f))))
            .padding(horizontal = 18.dp, vertical = 22.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(MuseaIcons.LogoMark, null, Modifier.size(47.dp), tint = palette.deep)
            Column(Modifier.padding(start = 14.dp).weight(1f)) {
                Text(title, style = textStyle(18, 650, color = palette.deep))
                val version = if (newer) "v${BuildConfig.VERSION_NAME}  →  v${info.version}" else "Musea  v${BuildConfig.VERSION_NAME}"
                val size = if (newer && info.size > 0uL) "   ·   %.1f MB".format(info.size.toDouble() / 1048576) else ""
                Text(version + size, style = textStyle(13, 450, color = palette.deep), modifier = Modifier.padding(top = 4.dp))
            }
            if (checking) CircularProgressIndicator(Modifier.size(20.dp), color = palette.deep, strokeWidth = 2.dp)
        }
        if (newer && info.notes.isNotBlank()) {
            Text("本次更新", style = textStyle(15, 600, color = Ink.Text), modifier = Modifier.padding(top = 22.dp))
            Text(info.notes, style = textStyle(14, 400, 1.55f, color = Ink.Sub), modifier = Modifier.padding(top = 8.dp))
        }
        val caption = when {
            vm.error.isNotBlank() -> vm.error
            vm.preview -> "体验版与正式版独立安装，数据互不影响。"
            browserOnly -> "请前往发布页查看可用的安装包。"
            vm.phase == UpdatePhase.Ready -> "安装包已通过完整性校验，安装需要系统确认。"
            downloading -> "可以收起此面板，下载会在应用运行期间继续。"
            else -> ""
        }
        if (caption.isNotEmpty()) Text(caption, style = textStyle(13, 400, 1.5f, color = Ink.Sub),
            modifier = Modifier.padding(top = 14.dp))
    }
    Spacer(Modifier.height(22.dp))
    val label = when {
        checking -> "正在检查…"
        downloading -> "正在下载  ${(vm.progress * 100).toInt()}%"
        browserOnly -> "打开正式版下载页"
        vm.phase == UpdatePhase.Ready -> "立即安装"
        vm.phase == UpdatePhase.Available -> if (vm.error.isEmpty()) "下载更新" else "重试下载"
        else -> "重新检查"
    }
    Box(Modifier.fillMaxWidth().height(52.dp).clip(RoundedCornerShape(18.dp)).background(palette.deep)
        .clickable(enabled = !checking && !downloading) {
            when {
                browserOnly -> openPage()
                vm.phase == UpdatePhase.Available -> vm.download()
                vm.phase != UpdatePhase.Ready -> vm.check()
                context.packageManager.canRequestPackageInstalls() -> install()
                else -> runCatching {
                    permission.launch(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, "package:${context.packageName}".toUri()))
                }.onFailure { vm.installFailed("无法打开安装权限设置，请在浏览器中下载。") }
            }
        }, contentAlignment = Alignment.Center) {
        if (downloading) {
            val fill by animateFloatAsState(vm.progress, label = "download")
            Box(Modifier.align(Alignment.CenterStart).fillMaxHeight().fillMaxWidth(fill).background(Color.White.copy(alpha = .18f)))
        }
        Text(label, style = textStyle(16, 600, color = Color.White))
    }
    if (!browserOnly) Box(Modifier.fillMaxWidth().height(48.dp).clickable { openPage() }, contentAlignment = Alignment.Center) {
        Text("在浏览器中打开  ↗", style = textStyle(14, 500, color = palette.deep))
    }
}
