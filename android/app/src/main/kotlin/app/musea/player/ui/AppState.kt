package app.musea.player.ui

import androidx.compose.runtime.staticCompositionLocalOf
import app.musea.player.core.Prefs
import app.musea.player.core.Video
import app.musea.player.playback.PlaybackEngine
import app.musea.player.playback.PlayerUiState

enum class Tab(val label: String) {
    HOME("首页"),
    SEARCH("搜索"),
    LIBRARY("音乐库"),
}

/** 底部抽屉。 */
sealed interface Sheet {
    data object Queue : Sheet
    data object Palette : Sheet
    data object Settings : Sheet
    data object Update : Sheet
    data class Comments(val bvid: String) : Sheet
    data object Login : Sheet
    data class PlatformLogin(val provider: String) : Sheet
    data class Videos(val key: String, val query: String) : Sheet
    data class Parts(val bvid: String) : Sheet
}

/** 页面能做的几个动作，由根布局提供。 */
class AppActions(
    val openPlayer: () -> Unit,
    val openSheet: (Sheet) -> Unit,
    /** 多分 P 的视频先弹选集，否则直接播第一 P。 */
    val play: (Video) -> Unit,
    /** 切到搜索页并搜索；空串表示只打开搜索页。 */
    val search: (String) -> Unit,
    val openTab: (Tab) -> Unit,
    val toast: (String) -> Unit,
)

val LocalActions = staticCompositionLocalOf<AppActions> { error("AppActions 未提供") }
val LocalEngine = staticCompositionLocalOf<PlaybackEngine> { error("PlaybackEngine 未提供") }
val LocalPlayerState = androidx.compose.runtime.compositionLocalOf { PlayerUiState() }
val LocalPrefs = staticCompositionLocalOf { Prefs() }
val LocalDismissSheet = staticCompositionLocalOf<() -> Unit> { {} }

val LocalCoverOrigin = androidx.compose.runtime.compositionLocalOf {
    androidx.compose.runtime.mutableStateOf<Any>(app.musea.player.ui.player.NowCoverKey)
}
