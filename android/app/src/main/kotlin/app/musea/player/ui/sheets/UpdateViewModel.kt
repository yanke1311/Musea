package app.musea.player.ui.sheets

import android.app.Application
import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import app.musea.player.BuildConfig
import app.musea.player.core.userText
import kotlinx.coroutines.*
import musea.core.UpdateInfo
import java.io.File
import java.time.LocalDate

internal enum class UpdatePhase { Idle, Checking, Available, Downloading, Ready, Failed }

internal class UpdateViewModel(app: Application) : AndroidViewModel(app) {
    private val prefs = app.getSharedPreferences("updates", Context.MODE_PRIVATE)
    private val folder = File(app.cacheDir, "updates")
    var phase by mutableStateOf(UpdatePhase.Idle)
        private set
    var info by mutableStateOf<UpdateInfo?>(null)
        private set
    var error by mutableStateOf("")
        private set
    var progress by mutableFloatStateOf(0f)
        private set
    var hasUpdate by mutableStateOf(prefs.getString("availableFor", "") == BuildConfig.VERSION_NAME)
        private set
    val preview = BuildConfig.APPLICATION_ID != "app.musea.player"
    val apk get() = File(folder, requireNotNull(info).name)
    val page get() = "https://github.com/yanke1311/Musea/releases/" +
        (info?.version?.takeIf { it.isNotEmpty() }?.let { "tag/v$it" } ?: "latest")

    fun checkDaily() {
        if ((phase == UpdatePhase.Idle || phase == UpdatePhase.Failed || phase == UpdatePhase.Available) &&
            prefs.getString("day", "") != LocalDate.now().toString()) check()
    }

    fun check() {
        if (phase == UpdatePhase.Downloading || phase == UpdatePhase.Checking) return
        phase = UpdatePhase.Checking
        prefs.edit { putString("day", LocalDate.now().toString()) }
        error = ""
        viewModelScope.launch {
            try {
                val result = withContext(Dispatchers.IO) { musea.core.checkUpdate(BuildConfig.VERSION_NAME) }
                info = result
                hasUpdate = result.version.isNotEmpty()
                prefs.edit { putString("availableFor", if (hasUpdate) BuildConfig.VERSION_NAME else "") }
                phase = if (hasUpdate) UpdatePhase.Available else UpdatePhase.Idle
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                error = e.userText()
                phase = UpdatePhase.Failed
            }
        }
    }

    fun download() {
        val release = info ?: return
        if (preview || phase != UpdatePhase.Available || release.size == 0uL) return
        val target = apk
        val part = File(folder, release.name + ".part")
        progress = 0f
        error = ""
        phase = UpdatePhase.Downloading
        viewModelScope.launch {
            val monitor = launch {
                while (isActive) {
                    progress = (part.length().toFloat() / release.size.toFloat()).coerceIn(0f, .99f)
                    delay(200)
                }
            }
            try {
                withContext(Dispatchers.IO) {
                    folder.mkdirs()
                    folder.listFiles()?.filter { it != part }?.forEach { it.delete() }
                    musea.core.downloadUpdate(release, part.absolutePath)
                    check(part.renameTo(target)) { "无法保存安装包，请检查可用空间。" }
                }
                progress = 1f
                phase = UpdatePhase.Ready
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                error = e.userText()
                phase = UpdatePhase.Available
            } finally {
                monitor.cancel()
            }
        }
    }

    fun installFailed(message: String) {
        error = message
        if (!apk.isFile) phase = UpdatePhase.Available
    }
}
