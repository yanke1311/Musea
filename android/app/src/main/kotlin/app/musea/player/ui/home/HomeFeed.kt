package app.musea.player.ui.home

import java.util.Calendar
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.musea.player.core.*
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.*
import musea.core.CatalogKind
import musea.core.SearchItem
import org.json.JSONArray
import org.json.JSONObject

/** 在线发现最多留多少条，内置片单只做垫底。 */
private const val ONLINE_LIMIT = 48
private const val TOTAL_LIMIT = 60

internal object HomeFeed {
    /** 在线发现在前、内置片单垫底；跨轮保留已发现的条目，总量封顶。 */
    fun merge(bundledIds: Set<String>, starter: List<Video>, fresh: List<Video>, existing: List<Video>): List<Video> {
        val ids = HashSet<String>()
        val titles = HashSet<String>()
        val merged = mutableListOf<Video>()
        fun append(candidates: List<Video>, bundled: Boolean, limit: Int) {
            for (row in candidates) {
                if (merged.size >= limit) break
                val title = row.rawTitle.trim().lowercase()
                if (row.bvid.isEmpty() || title.isEmpty()) continue
                if ((row.bvid in bundledIds) != bundled) continue
                if (ids.contains(row.bvid) || titles.contains(title)) continue
                ids += row.bvid
                titles += title
                merged += row
            }
        }
        append(fresh, false, ONLINE_LIMIT)
        append(existing, false, ONLINE_LIMIT)
        append(existing, true, TOTAL_LIMIT)
        append(starter, true, TOTAL_LIMIT)
        return merged
    }

    // 磁盘缓存用于启动首屏，只有本次运行内成功拉取过的数据才跳过刷新。
    fun isFresh(updatedAt: Long?, now: Long) =
        updatedAt != null && now - updatedAt in 0 until 30 * 60_000L

    fun shouldRotate(shown: Long, left: Long?, now: Long): Boolean {
        if (left != null && now - left >= 30 * 60_000L) return true
        val previous = Calendar.getInstance().apply { timeInMillis = shown }
        val today = Calendar.getInstance().apply { timeInMillis = now }
        return previous.get(Calendar.YEAR) != today.get(Calendar.YEAR) ||
            previous.get(Calendar.DAY_OF_YEAR) != today.get(Calendar.DAY_OF_YEAR)
    }

    fun candidates(picks: List<Video>, personal: List<Video>, current: List<Video>) =
        (personal + picks + current).distinctBy { it.bvid }.associateBy { it.bvid }

}

data class HomeUi(
    val daily: List<SearchItem> = emptyList(),
    val lists: List<SearchItem> = emptyList(),
    val artists: List<SearchItem> = emptyList(),
    val picks: List<SearchItem> = emptyList(),
    val live: List<SearchItem> = emptyList(),
    val full: List<SearchItem> = emptyList(),
    val source: String = "",
    val loading: Boolean = true,
    val changing: Boolean = false,
    val notice: String = "",
)

internal suspend fun <T> optional(block: suspend () -> T): T? = try {
    block()
} catch (e: Exception) {
    if (e is CancellationException) throw e
    null
}

class HomeViewModel : ViewModel() {
    private val state = MutableStateFlow(HomeUi())
    val ui = state.asStateFlow()
    private val selected = MutableStateFlow("")
    private val refresh = MutableStateFlow(0)
    private var pool = emptyList<SearchItem>()
    private var starters = emptyList<SearchItem>()
    private var liveJob: Job? = null
    private var round = 0
    private var lastRefresh = 0L
    private var fullPage = false
    private var lastScope = emptyMap<String, String>()

    init {
        viewModelScope.launch {
            val cacheScopes = combine(MuseaCore.scopes, MuseaCore.playableOnly) { tags, playable ->
                tags.mapValues { MuseaCore.cacheScope(it.value, playable) }
            }
            combine(MuseaCore.active, cacheScopes, selected, refresh, MuseaCore.curatedMode) { ids,tags,scope,_,mode ->
                Triple(ids,tags,scope to mode)
            }.collectLatest { (ids,tags,config) ->
                val scope = config.first.takeIf { it in ids }.orEmpty()
                liveJob?.cancelAndJoin()
                pool = emptyList()
                val enabled = MuseaCore.providers.value.filter { it.enabled }.map { it.id }
                val music = enabled.filter { it != "bilibili" && (it in ids || it in tags && MuseaCore.restoring.value) && (scope.isEmpty() || it == scope) }
                val sameSession = ids.all { lastScope[it] == tags[it] }
                val old = if (sameSession) state.value else HomeUi()
                lastScope = tags
                state.value = HomeUi(source = scope, loading = true,
                    daily = old.daily.filter { it.provider in music },
                    lists = old.lists.filter { it.provider in music },
                    artists = old.artists.filter { it.provider in music || it.provider=="bilibili" && it.provider in ids },
                    live = old.live.filter { it.provider in ids }, full = old.full.filter { it.provider in ids })
                val sections = mutableMapOf<String,List<SearchItem>>()
                var ups = emptyList<musea.core.Artist>()
                fun publish() {
                    fun mix(kind: String): List<SearchItem> {
                        val groups = JSONArray()
                        music.forEach { groups.put(sections["$it-$kind"].orEmpty().encodeRows()) }
                        val request = JSONObject().put("kind",kind).put("groups",groups)
                        if (kind=="artists") {
                            request.put("daily",state.value.daily.encodeRows()).put("full",true)
                            val creators = JSONArray()
                            if (scope.isEmpty()) ups.forEach { creators.put(JSONObject().put("name",it.name).put("tag",it.tag)) }
                            request.put("ups",creators)
                        }
                        return JSONObject(musea.core.selectFeed(request.toString())).getJSONArray("rows").decodeRows()
                    }
                    val daily=mix("daily")
                    state.update { it.copy(daily=daily) }
                    val lists=mix("recommend")
                    val artists=mix("artists")
                    state.update { it.copy(lists=lists.ifEmpty { it.lists }, artists=artists.ifEmpty { it.artists }) }
                }
                for (id in music) for (kind in listOf("daily","recommend","artists")) {
                    sections["$id-$kind"] = HomeCache.read(id,kind,tags[id].orEmpty())
                }
                val bili="bilibili" in ids
                if (bili) {
                    starters = musea.core.starterPicks()
                    ups = Settings.readHomeArtists().map { musea.core.Artist(it.name,it.tag) }
                    val picks = Settings.readHomePicks().map { it.asItem() }
                    state.update { it.copy(picks=picks) }
                } else starters=emptyList()
                publish()
                val stamp=stamp()
                if (stamp.isNotEmpty()) {
                    val home=HomeCache.read("mixed","home",stamp)
                    val live=HomeCache.read("mixed","live",stamp)
                    state.update { it.copy(live=home.ifEmpty { it.live },full=live.ifEmpty { it.full }) }
                }
                if (ids.isEmpty()) { state.update { it.copy(loading = false) }; return@collectLatest }
                round=history().optInt("round")
                suspend fun accept(id:String,kind:String,items:List<SearchItem>?) {
                    if(items == null || (items.isEmpty() && kind != "daily")) return
                    currentCoroutineContext().ensureActive()
                    sections["$id-$kind"]=items
                    publish()
                    HomeCache.save(id,kind,tags[id].orEmpty(),items)
                }
                coroutineScope {
                    if (bili) {
                        launch {
                            val videos = optional { MuseaCore.catalog { it.discover("") } }.orEmpty().distinctVideos()
                            if (videos.isNotEmpty()) {
                                val merged = HomeFeed.merge(starters.map { it.id }.toSet(), emptyList(), videos, Settings.readHomePicks())
                                state.update { it.copy(picks=merged.map { row -> row.asItem() }) }
                                Settings.saveHomePicks(merged)
                            }
                        }
                        launch {
                            val people=optional { MuseaCore.catalog { it.discoverArtists("") } }.orEmpty().filter { it.tag.contains("UP 主") }
                            if (people.isNotEmpty()) {
                                ups=people
                                Settings.saveHomeArtists(people.map { ArtistInfo(it.name,it.tag) })
                                publish()
                            }
                        }
                    }
                    val days=music.filter { it in ids }.map { id ->
                        launch {
                            val day=optional { MuseaCore.catalog { it.catalog(id,CatalogKind.DAILY,"") } }
                            accept(id,"daily",day)
                        }
                    }
                    for (id in music.filter { it in ids }) launch {
                        accept(id,"recommend",optional { MuseaCore.catalog { it.catalog(id,CatalogKind.RECOMMEND,"") } })
                    }
                    days.joinAll()
                    changeBatch(fullPage)
                    for (id in music.filter { it in ids }) launch {
                        val names=sections["$id-daily"].orEmpty().map { it.author.substringBefore(" / ") }.distinct().take(9)
                        accept(id,"artists",optional { MuseaCore.catalog { it.recommendedArtists(id,names) } })
                    }
                }
                lastRefresh = System.currentTimeMillis()
                state.update { it.copy(loading = false) }
                if (fullPage && state.value.full.isEmpty() && !state.value.changing) changeBatch(true)
            }
        }
    }

    private fun Video.asItem() = SearchItem("bilibili",4u,bvid,"bilibili:$bvid:0",rawTitle,up,cover,duration,0u)
    private suspend fun history() = runCatching { JSONObject(Settings.liveHistory()) }.getOrDefault(JSONObject())
    private fun stamp():String {
        val ids=MuseaCore.active.value
        val tags=lastScope
        if (ids.isEmpty() || ids.any { it !in tags }) return ""
        return ids.joinToString(":") { tags.getValue(it) } + ":" + selected.value + ":" + MuseaCore.curatedMode.value
    }

    fun source(id: String) { selected.value = id }
    fun reload() { refresh.value++ }
    fun resume() {if(lastRefresh>0 && !HomeFeed.isFresh(lastRefresh,System.currentTimeMillis()))reload()}
    fun full(value:Boolean) {
        fullPage = value
        if (!state.value.loading && (if (value) state.value.full else state.value.live).isEmpty()) changeBatch(value)
    }

    private suspend fun replenish(ids:List<String>) = coroutineScope {
        val turn = round++
        val jobs=ids.flatMap { id ->
            val seeds = state.value.daily.filter { id=="bilibili" || it.provider==id }.distinctBy { it.author.substringBefore(" / ") }
            val chosen=List(minOf(3,seeds.size)) { seeds[(turn*3+it)%seeds.size] }
            (if (id=="bilibili") listOf(true) else listOf(true,false)).map { video ->
                async {
                    optional { MuseaCore.catalog { client -> client.performances(id,
                        chosen.map { it.author.substringBefore(" / ") }, chosen.map { it.title }, turn.toUInt(), video) } }.orEmpty()
                }
            }
        }
        val incoming = jobs.awaitAll().flatten()
        currentCoroutineContext().ensureActive()
        pool=(incoming+pool).distinctBy { it.key }.groupBy { it.provider to it.isVideo }.values.flatMap { it.take(96) }
    }

    fun changeBatch(full:Boolean) {
        liveJob?.cancel()
        liveJob=viewModelScope.launch {
            val ids = MuseaCore.active.value
            if (ids.isEmpty()) return@launch
            state.update { it.copy(changing=true,notice="") }
            try {
                val old=if(full)state.value.full else state.value.live
                val size=if(full)12 else 4
                val history=history()
                suspend fun choose(relax:Boolean) = withContext(Dispatchers.Default) {
                    val input=JSONObject().put("kind","live").put("full",full).put("daily",state.value.daily.encodeRows())
                        .put("history",history).put("round",round).put("mode",MuseaCore.curatedMode.value)
                        .put("pool",pool.filter { it.provider in ids }.encodeRows())
                        .put("discovery",state.value.picks.encodeRows()).put("bundled",starters.encodeRows()).put("relax",relax)
                    JSONObject(musea.core.selectFeed(input.toString()))
                }
                var result=choose(false)
                for (attempt in 1..2) {
                    if(result.getJSONArray("rows").length()==size && (result.optInt("videos") >= (if(full)8 else 3) || attempt==2))break
                    replenish(ids)
                    result=choose(attempt==2)
                }
                val batch=result.getJSONArray("rows").decodeRows()
                if (batch.isNotEmpty() && (old.isEmpty() || batch.size==size)) {
                    state.update { if(full)it.copy(full=batch) else it.copy(live=batch) }
                    Settings.saveLiveHistory(result.getJSONObject("history").toString())
                    HomeCache.save("mixed",if(full)"live" else "home",stamp(),batch)
                } else state.update {it.copy(notice=if(old.isEmpty())"暂时没有可用现场" else "没有足够的新现场，已保留上一批")}
                state.update { it.copy(changing=false) }
                if (full && fullPage && result.optInt("videos") < 8) {
                    delay(700)
                    if (fullPage) replenish(ids)
                }
            } catch(e:CancellationException){throw e}
            catch(e:Exception){state.update {it.copy(notice="现场刷新失败，请重试")}}
            finally { if(isActive)state.update {it.copy(changing=false)} }
        }
    }
}
