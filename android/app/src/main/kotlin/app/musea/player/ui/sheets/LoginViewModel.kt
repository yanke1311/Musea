package app.musea.player.ui.sheets

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Base64
import androidx.compose.runtime.*
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.musea.player.core.MuseaCore
import app.musea.player.core.providerName
import app.musea.player.core.userText
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import musea.core.MuseaException

// 切换到官方应用或旋转屏幕时保留同一次授权，二维码和链接仅保存在内存中。
internal class LoginViewModel : ViewModel() {
    var qr by mutableStateOf<Bitmap?>(null)
        private set
    var link by mutableStateOf<String?>(null)
        private set
    var hint by mutableStateOf("")
        private set
    var busy by mutableStateOf(false)
        private set
    var handoff by mutableStateOf(false)
    val resumed = MutableStateFlow(false)
    private var job: Job? = null

    fun albumResult(saved: Boolean, opened: Boolean) {
        hint = when {
            !saved -> "未能写入相册，请检查可用存储空间，或用另一台设备扫码"
            !opened -> "已保存，请手动打开网易云音乐，用扫一扫从相册识别，完成后返回"
            else -> "请从网易云音乐扫一扫的相册中选取刚保存的二维码，确认后返回"
        }
    }

    fun openFailed() {
        hint = "未找到可处理授权链接的官方应用或浏览器，请改用二维码"
    }

    fun close() {
        job?.cancel()
        job = null
        reset()
        hint = ""
    }

    private fun reset() {
        qr = null
        link = null
        handoff = false
        busy = false
    }

    fun start(provider: String, direct: Boolean) {
        close()
        val id = android.os.SystemClock.elapsedRealtimeNanos()
        val platform = providerName(provider)

        busy = true
        hint = "正在创建授权请求…"
        job = viewModelScope.launch {
            var consecutive = 0
            try {
                val (image, url) = MuseaCore.search { client ->
                    if (provider == "bilibili") {
                        val code = client.loginCode(id)
                        val side = code.size + 8
                        val pixels = IntArray(side * side) { android.graphics.Color.WHITE }
                        code.cells.forEachIndexed { i, cell ->
                            if (cell.toInt() != 0) pixels[(4 + i / code.size) * side + 4 + i % code.size] = android.graphics.Color.BLACK
                        }
                        Bitmap.createBitmap(pixels, side, side, Bitmap.Config.ARGB_8888) to null
                    } else {
                        val encoded = client.musicLogin(provider, id)
                        val bytes = Base64.decode(encoded.substringAfter(','), Base64.DEFAULT)
                        requireNotNull(BitmapFactory.decodeByteArray(bytes, 0, bytes.size)) to client.authorizationUrl(id)
                    }
                }
                qr = image
                hint = "请用 $platform App 扫码"

                var first = true
                while (isActive) {
                    // QQ 先订阅授权通知，再打开确认页。
                    if (provider != "qqmusic") delay(if (consecutive == 0) 1500 else 1000L shl (consecutive - 1))
                    // 网易云的状态查询不依赖持续连接，切回前台后再发下一次请求。
                    if (provider == "netease") resumed.first { it }
                    val status = MuseaCore.search { if (provider == "bilibili") it.pollLogin(id) else it.musicPoll(id) }
                    if (status == "retry") {
                        consecutive++
                        hint = "网络暂时中断，正在重试，请勿刷新二维码"
                        continue
                    }
                    if (consecutive > 0) {
                        hint = "连接已恢复，请用 $platform App 扫码"
                        consecutive = 0
                    }
                    when (status) {
                        "scanned" -> {
                            hint = "请在 $platform App 确认登录"
                        }
                        "expired" -> {
                            hint = "授权已过期，请重试"
                            break
                        }
                        "confirmed" -> {
                            hint = "正在验证账号…"
                            link = null
                            qr = null
                            MuseaCore.confirmLogin(id, provider)
                            break
                        }
                        "waiting" -> if (first) {
                            link = url
                            handoff = direct && url != null
                            if (direct && url == null) hint = "当前链接不支持本机授权，请扫码"
                            else if (direct) hint = "请在 QQ 音乐确认后返回 Musea"
                        }
                    }
                    first = false
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                hint = when (e) {
                    is MuseaException.InvalidInput -> "本次登录已结束，请重新获取二维码"
                    is MuseaException -> e.userText()
                    else -> "登录未完成，请重新获取二维码"
                }
            } finally {
                if (isActive) reset()
                withContext(NonCancellable) { runCatching { MuseaCore.search { it.cancelLogin(id) } } }
            }
        }
    }
}
