package app.musea.player

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.musea.player.core.Settings
import app.musea.player.playback.PlaybackEngine
import app.musea.player.ui.MuseaRoot
import app.musea.player.ui.search.SearchViewModel
import app.musea.player.ui.theme.Ink

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // 系统栏的强制对比度会在透明导航栏上盖一层灰，关掉才能和页面连成一片。
        if (android.os.Build.VERSION.SDK_INT >= 29) {
            window.isNavigationBarContrastEnforced = false
            window.isStatusBarContrastEnforced = false
        }
        val engine = PlaybackEngine.get(application)
        setContent {
            // 设置从磁盘读出来之前先铺页面底色，避免闪一下默认配色。
            val prefs by Settings.prefs.collectAsStateWithLifecycle(initialValue = null)
            val current = prefs
            if (current == null) {
                Box(Modifier.fillMaxSize().background(Ink.Page))
            } else {
                MuseaRoot(engine = engine, prefs = current, searchVm = viewModel())
            }
        }
    }
}
