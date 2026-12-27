package app.musea.player

import android.app.Application
import app.musea.player.core.MuseaCore
import app.musea.player.core.Settings

/**
 * 进程入口：在这里打开 Rust core 的播放库和设置存储。
 * 封面用 Coil 的默认加载器（自带 OkHttp 网络层和磁盘缓存）。
 */
class MuseaApp : Application() {
    private external fun initVerifier(context: android.content.Context)

    override fun onCreate() {
        super.onCreate()
        // QQ 扫码的 WebSocket 使用 rustls-native-certs；它在 Android 上默认只查 Termux 路径。
        listOf("/apex/com.android.conscrypt/cacerts", "/system/etc/security/cacerts")
            .firstOrNull { java.io.File(it).canRead() }
            ?.let { android.system.Os.setenv("SSL_CERT_DIR", it, false) }
        System.loadLibrary("musea_android")
        initVerifier(this)
        Settings.init(this)
        MuseaCore.init(this)
    }
}
