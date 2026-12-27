package app.musea.player.core

import kotlinx.coroutines.runBlocking
import musea.core.SearchItem
import musea.core.selectFeed
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class CatalogTest {
    private fun row(i: Int) = SearchItem("netease",4u,"mv:$i","netease:mv:$i","测试$i (Live)","歌手$i","","4:00",0u)

    @Test fun rustSelectorAndAndroidCacheUseTheSameIdentity() = runBlocking {
        val items = List(36, ::row)
        val request = JSONObject().put("kind","live").put("full",true).put("pool",items.encodeRows())
        val first = JSONObject(selectFeed(request.toString()))
        val batch = first.getJSONArray("rows").decodeRows()
        assertEquals(12,batch.size)
        val next = JSONObject(selectFeed(request.put("history",first.getJSONObject("history")).toString()))
        assertTrue(next.getJSONArray("rows").decodeRows().none { it in batch })
        try {
            HomeCache.save("fixture","daily","user-a",batch)
            HomeCache.save("fixture","daily","user-a",emptyList())
            assertEquals(batch,HomeCache.read("fixture","daily","user-a"))
            assertTrue(HomeCache.read("fixture","daily","user-b").isEmpty())
        } finally { HomeCache.clear("fixture") }
    }
}
