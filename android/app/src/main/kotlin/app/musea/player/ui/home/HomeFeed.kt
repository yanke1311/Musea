package app.musea.player.ui.home

import app.musea.player.core.Video
import java.util.Calendar

/** 一批精选的条数：1 条主推 + 5 条横向卡片。 */
internal const val BATCH = 6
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

    /** 凑一批：没展示过的排前面，其次是最久没展示的；凑不满才沿用上一批的条目。 */
    fun assemble(
        picks: List<Video>, bundledIds: Set<String>, recent: List<String>, heroes: List<String>,
        personal: List<Video>, current: List<Video> = emptyList(),
    ): Pair<List<Video>, musea.core.HomeBatch> {
        val byId = candidates(picks, personal, current)
        val suggestions = personal.map { it.bvid }.toSet()
        val rows = byId.values.map {
            musea.core.HomeCandidate(it.bvid, it.rawTitle, it.bvid in bundledIds, it.bvid in suggestions)
        }
        val batch = musea.core.homeBatch(rows, recent, heroes, current.map { it.bvid })
        return batch.ids.map(byId::getValue) to batch
    }
}
