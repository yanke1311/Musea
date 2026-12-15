package app.musea.player.ui.home

import app.musea.player.core.Video
import org.junit.Assert.*
import org.junit.Test

class HomeFeedTest {
    private fun video(i: Int) = Video("BV$i", "Song $i", "Artist", "", "")
    private val pool = (1..18).map(::video)

    @Test fun previousBatchOnlyFillsMissingVideos() {
        val old = video(1).copy(rawTitle = "old", cover = "old")
        val candidates = HomeFeed.candidates(listOf(video(1)), listOf(video(2)), listOf(old, video(3)))
        assertEquals(listOf(video(2), video(1), video(3)), candidates.values.toList())
    }

    @Test fun cachedRecommendationsRefreshOnLaunchAndExpiry() {
        assertFalse(HomeFeed.isFresh(null, 1000))
        assertTrue(HomeFeed.isFresh(1000, 2000))
        assertFalse(HomeFeed.isFresh(1000, 1000 + 30 * 60_000L))
    }

    @Test fun rotateAfterAbsenceOrDayChangeButNotShortPlayback() {
        val noon = java.util.Calendar.getInstance().apply { set(2026, 11, 31, 12, 0, 0) }.timeInMillis
        val hour = 3_600_000L
        assertFalse(HomeFeed.shouldRotate(noon, noon + hour, noon + hour + 2000))
        assertTrue(HomeFeed.shouldRotate(noon, noon, noon + hour / 2))
        assertTrue(HomeFeed.shouldRotate(noon, noon + 12 * hour - 2000, noon + 12 * hour))
    }

    @Test fun onlineFirstDeduplicatesAndCapsCache() {
        val starter = pool.take(12)
        val fresh = (20..90).map(::video)
        val merged = HomeFeed.merge(starter.map { it.bvid }.toSet(), starter,
            listOf(video(19).copy(rawTitle = " song 20 ")) + fresh, fresh)
        assertEquals(60, merged.size)
        assertEquals(video(19).bvid, merged.first().bvid)
        assertFalse(video(20) in merged)
        assertEquals(starter, merged.takeLast(12))
    }
}
