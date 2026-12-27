package app.musea.player.core

import android.content.Context
import android.util.AtomicFile
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import musea.core.SearchItem
import org.json.JSONArray
import org.json.JSONObject

internal fun List<SearchItem>.encodeRows() = JSONArray().apply {
    for (item in this@encodeRows) put(JSONObject().apply {
        put("provider", item.provider)
        put("id", item.id)
        put("key", item.key)
        put("kind", item.kind.toInt())
        put("title", item.title)
        put("author", item.author)
        put("cover", item.cover)
        put("duration", item.duration)
        put("rank", item.rank.toInt())
        if (item.provider == "bilibili") put("bvid", item.id)
    })
}

internal fun JSONArray.decodeRows() = List(length()) { index ->
    val row = getJSONObject(index)
    SearchItem(row.getString("provider"), row.optInt("kind").toUByte(), row.optString("id"),
        row.optString("key"), row.getString("title"), row.optString("author"),
        row.optString("cover"), row.optString("duration"), row.optInt("rank").toUInt())
}

/** 每个区块只存最后一次有效元数据。封面仍由 Coil 管理。 */
internal object HomeCache {
    private lateinit var dir: File
    fun init(context: Context) { dir = File(context.cacheDir, "catalog-v1") }
    private fun file(id: String, section: String): AtomicFile {
        require(id.matches(Regex("[a-z]+")) && section.matches(Regex("[a-zA-Z0-9_-]+")))
        return AtomicFile(File(dir, "$id-$section.json"))
    }
    suspend fun read(id: String, section: String, tag: String): List<SearchItem> = withContext(Dispatchers.IO) {
        if (tag.isEmpty()) return@withContext emptyList()
        runCatching {
            val saved = JSONObject(file(id, section).readFully().decodeToString())
            if (saved.getString("tag") != tag) emptyList() else saved.getJSONArray("rows").decodeRows()
        }.getOrDefault(emptyList())
    }

    suspend fun save(id: String, section: String, tag: String, rows: List<SearchItem>) = withContext(Dispatchers.IO) {
        if (tag.isEmpty()) return@withContext
        val data = JSONObject().put("tag", tag).put("rows", rows.take(300).encodeRows()).toString().encodeToByteArray()
        try {
            synchronized(this@HomeCache) {
                val target = file(id, section)
                val stream = target.startWrite()
                try { stream.write(data); target.finishWrite(stream) }
                catch (e: Exception) { target.failWrite(stream); throw e }
            }
        } catch (_: java.io.IOException) {
            // 缓存目录可能被系统回收，不影响已返回的目录内容。
        }
    }

    @Synchronized fun clear(id: String, includeMixed: Boolean = false) {
        dir.listFiles()?.filter { it.name.startsWith("$id-") || (includeMixed && it.name.startsWith("mixed-")) }?.forEach { it.delete() }
    }
}
