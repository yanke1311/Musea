package app.musea.player

import android.app.Application
import app.musea.player.core.MuseaCore
import app.musea.player.core.Settings

/**
 * 进程入口：在这里打开 Rust core 的播放库和设置存储。
 * 封面用 Coil 的默认加载器（自带 OkHttp 网络层和磁盘缓存）。
 */
class MuseaApp : Application() {
    override fun onCreate() {
        super.onCreate()
        MuseaCore.init(this)
        Settings.init(this)
    }
}
