package app.musea.player.core

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.PreferenceDataStoreFactory
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.floatPreferencesKey
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStoreFile
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import org.json.JSONArray
import org.json.JSONObject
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
    val subtitles: Boolean = true,
    val translations: Boolean = true,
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
        val subtitles = booleanPreferencesKey("bili_subtitles")
        val translations = booleanPreferencesKey("translations")
        val lyricSize = intPreferencesKey("lyric_size")
        val lyricOffset = floatPreferencesKey("lyric_offset")
        val history = stringPreferencesKey("search_history")
        val lastPlayed = stringPreferencesKey("home_last_played")
        val liveRounds = stringPreferencesKey("live_rounds")
        val homeRecent = stringPreferencesKey("home_recent")
        val homeHeroes = stringPreferencesKey("home_heroes")
        val homePicks = stringPreferencesKey("home_picks")
        val homeRelated = stringPreferencesKey("home_related")
        val homeRelatedSeed = stringPreferencesKey("home_related_seed")
        val homeRelatedTitle = stringPreferencesKey("home_related_title")
        val homeArtists = stringPreferencesKey("home_artists")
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
                subtitles = p[Keys.subtitles] ?: true,
                translations = p[Keys.translations] ?: true,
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

    suspend fun setSubtitles(value: Boolean) = store.edit { it[Keys.subtitles] = value }
    suspend fun setTranslations(value: Boolean) = store.edit { it[Keys.translations] = value }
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

    // ---------- 首页发现的落盘缓存 ----------
    // 冷启动先画缓存，再联网刷新。标题里可能有换行和分隔符，统一按 JSON 编码，解析失败就当没有缓存。

    suspend fun rememberPlayed(bvid: String, title: String) = store.edit {
        it[Keys.lastPlayed] = "$bvid\n$title"
    }

    suspend fun lastPlayed(): Pair<String, String>? = store.data.first()[Keys.lastPlayed]?.let {
        it.substringBefore('\n') to it.substringAfter('\n')
    }

    suspend fun homeHistory(): Pair<List<String>, List<String>> {
        val data = store.data.first()
        return data[Keys.homeRecent].orEmpty().lines().filter { it.isNotBlank() } to
            data[Keys.homeHeroes].orEmpty().lines().filter { it.isNotBlank() }
    }

    suspend fun saveHomeHistory(recent: List<String>, heroes: List<String>) = store.edit {
        it[Keys.homeRecent] = recent.joinToString("\n")
        it[Keys.homeHeroes] = heroes.joinToString("\n")
    }

    suspend fun liveHistory() = store.data.first()[Keys.liveRounds] ?: "{}"
    suspend fun saveLiveHistory(value: String) = store.edit { it[Keys.liveRounds] = value }

    suspend fun clearDiscovery() = store.edit { data ->
        for (key in listOf(Keys.homeRecent, Keys.homeHeroes, Keys.homePicks, Keys.homeRelated,
            Keys.homeRelatedSeed, Keys.homeRelatedTitle, Keys.homeArtists, Keys.lastPlayed)) data.remove(key)
    }

    suspend fun readHomePicks(): List<Video> = readVideos(Keys.homePicks)
    suspend fun saveHomePicks(rows: List<Video>) = store.edit { it[Keys.homePicks] = encodeVideos(rows) }

    suspend fun readHomeRelated(): List<Video> = readVideos(Keys.homeRelated)
    suspend fun readHomeRelatedSeed(): String = store.data.first()[Keys.homeRelatedSeed].orEmpty()
    suspend fun readHomeRelatedTitle(): String = store.data.first()[Keys.homeRelatedTitle].orEmpty()
    suspend fun saveHomeRelated(rows: List<Video>, seed: String, title: String) = store.edit {
        it[Keys.homeRelatedSeed] = seed
        it[Keys.homeRelatedTitle] = title
        it[Keys.homeRelated] = encodeVideos(rows)
    }

    suspend fun readHomeArtists(): List<ArtistInfo> = store.data.first()[Keys.homeArtists]?.let { raw ->
        runCatching {
            val array = JSONArray(raw)
            (0 until array.length()).map { i ->
                val row = array.getJSONObject(i)
                ArtistInfo(row.getString("name"), row.getString("tag"))
            }
        }.getOrDefault(emptyList())
    }.orEmpty()

    suspend fun saveHomeArtists(rows: List<ArtistInfo>) = store.edit {
        it[Keys.homeArtists] = JSONArray().apply {
            rows.forEach { row -> put(JSONObject().put("name", row.name).put("tag", row.tag)) }
        }.toString()
    }

    private suspend fun readVideos(key: Preferences.Key<String>): List<Video> = store.data.first()[key]?.let { raw ->
        runCatching {
            val array = JSONArray(raw)
            (0 until array.length()).map { i ->
                val row = array.getJSONObject(i)
                Video(row.getString("bvid"), row.getString("title"), row.getString("up"), row.getString("cover"), row.getString("duration"))
            }
        }.getOrDefault(emptyList())
    }.orEmpty()

    private fun encodeVideos(rows: List<Video>): String = JSONArray().apply {
        rows.forEach { row ->
            put(
                JSONObject()
                    .put("bvid", row.bvid)
                    .put("title", row.rawTitle)
                    .put("up", row.up)
                    .put("cover", row.cover)
                    .put("duration", row.duration),
            )
        }
    }.toString()
}
