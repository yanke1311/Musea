package app.musea.player.core

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.floatPreferencesKey
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStoreFile
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlin.math.roundToInt

/** 外观和界面偏好。播放顺序、音量等由 core 自己保存，不在这里。 */
data class Prefs(
    /** 配色：色系（0..8）和色阶（0..5）。 */
    val family: Int = 0,
    val tone: Int = 2,
    /** 封面圆角档位：0 小、1 中、2 大。 */
    val radius: Int = 1,
    val dense: Boolean = false,
    val reduceMotion: Boolean = false,
    val lyricSize: Int = 24,
    val lyricOffset: Float = 0f,
) {
    val radiusDp: Int get() = listOf(10, 18, 26)[radius.coerceIn(0, 2)]
}

object Settings {
    private object Keys {
        val family = intPreferencesKey("palette_family")
        val tone = intPreferencesKey("palette_tone")
        val radius = intPreferencesKey("cover_radius")
        val dense = booleanPreferencesKey("dense_rows")
        val reduceMotion = booleanPreferencesKey("reduce_motion")
        val lyricSize = intPreferencesKey("lyric_size")
        val lyricOffset = floatPreferencesKey("lyric_offset")
        val history = stringPreferencesKey("search_history")
    }

    private const val HISTORY_MAX = 8

    private lateinit var store: DataStore<androidx.datastore.preferences.core.Preferences>

    fun init(context: Context) {
        if (::store.isInitialized) return
        store = PreferenceDataStoreFactory.create { context.preferencesDataStoreFile("musea_settings") }
    }

    val prefs: Flow<Prefs> by lazy {
        store.data.map { p ->
            Prefs(
                family = p[Keys.family] ?: 0,
                tone = p[Keys.tone] ?: 2,
                radius = p[Keys.radius] ?: 1,
                dense = p[Keys.dense] ?: false,
                reduceMotion = p[Keys.reduceMotion] ?: false,
                lyricSize = p[Keys.lyricSize] ?: 24,
                lyricOffset = p[Keys.lyricOffset] ?: 0f,
            )
        }
    }

    suspend fun current(): Prefs = prefs.first()

    suspend fun setPalette(family: Int, tone: Int) = store.edit {
        it[Keys.family] = family
        it[Keys.tone] = tone
    }

    suspend fun setRadius(index: Int) = store.edit { it[Keys.radius] = index }

    suspend fun setDense(value: Boolean) = store.edit { it[Keys.dense] = value }

    suspend fun setReduceMotion(value: Boolean) = store.edit { it[Keys.reduceMotion] = value }

    suspend fun setLyricSize(size: Int) = store.edit { it[Keys.lyricSize] = size.coerceIn(18, 34) }

    suspend fun setLyricOffset(seconds: Float) = store.edit { it[Keys.lyricOffset] = (seconds * 10f).roundToInt() / 10f }

    suspend fun update(block: (androidx.datastore.preferences.core.MutablePreferences) -> Unit) {
        store.edit { block(it) }
    }

    val history: Flow<List<String>> by lazy {
        store.data.map { p -> p[Keys.history]?.split('\n')?.filter { it.isNotBlank() }.orEmpty() }
    }

    suspend fun rememberSearch(term: String) {
        val value = term.trim()
        if (value.isEmpty()) return
        store.edit { p ->
            val next = (listOf(value) + p[Keys.history].orEmpty().split('\n')).filter { it.isNotBlank() }.distinct().take(HISTORY_MAX)
            p[Keys.history] = next.joinToString("\n")
        }
    }

    suspend fun clearHistory() = store.edit { it.remove(Keys.history) }
}
