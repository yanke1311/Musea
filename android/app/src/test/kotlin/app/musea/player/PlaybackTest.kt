package app.musea.player

import app.musea.player.core.*
import app.musea.player.playback.NowPlaying
import app.musea.player.playback.updated
import app.musea.player.ui.player.activeAt
import musea.core.*
import org.junit.Assert.*
import org.junit.Test

class PlaybackTest {
    @Test fun savingLoginImageDoesNotClaimAnAuthorizedAccount() {
        val vm = app.musea.player.ui.sheets.LoginViewModel()
        vm.albumResult(saved = false, opened = false)
        assertTrue(vm.hint.contains("未能写入相册"))
        vm.albumResult(saved = true, opened = false)
        assertTrue(vm.hint.contains("手动打开网易云音乐"))
        vm.albumResult(saved = true, opened = true)
        assertTrue(vm.hint.contains("扫一扫"))
        assertNull(vm.link)
    }

    private val track = Track("bilibili", "BV1:5", "合集 · 晚风", "UP", "", "合集", null)
    private val first = Playback(PlayState.PLAYING, 1, 2, track, "", "", 0, 0, false, true, false)

    @Test fun sameIdInAnotherProviderIsNotTheSameTrack() {
        val now = NowPlaying().updated(first).copy(favorite = true)
        val switched = now.updated(first.copy(track = track.copy(provider = "qqmusic")))
        assertFalse(switched.favorite)
        assertEquals("", switched.track?.bvid)
    }

    @Test fun musicAndVideoKeysRemainIndependent() {
        val song = SearchItem("netease", 0u, "42", "netease:42", "Song", "Artist", "", "", 0u)
        val mv = song.copy(id = "mv:42", key = "netease:mv:42", kind = 4u)
        assertFalse(song.toTrack().toInfo().isMv)
        assertTrue(mv.toTrack().toInfo().isMv)
        assertTrue(mv.toTrack().toInfo().bvid.isEmpty())
        assertEquals("netease:mv:42", mv.toTrack().key)
        assertThrows(IllegalArgumentException::class.java) { mv.toVideo() }
        assertThrows(IllegalArgumentException::class.java) { song.copy(provider="qqmusic").toTrack() }
    }

    @Test fun duplicateKeepsFavoriteButChangesQueueIdentity() {
        val now = NowPlaying().updated(first).copy(favorite = true)
        val next = now.updated(first.copy(entryId = 7))
        assertEquals(7L, next.track?.entryId)
        assertEquals("晚风", next.track?.name)
        assertTrue(next.favorite)
    }

    @Test fun removingCurrentClearsTrackAndFavorite() {
        val now = NowPlaying().updated(first).copy(favorite = true)
        val idle = now.updated(first.copy(state = PlayState.IDLE, entryId = null, track = null))
        assertNull(idle.track)
        assertFalse(idle.favorite)
    }

    @Test fun differentPartResetsFavoriteAndPosition() {
        val next = NowPlaying().updated(first).copy(favorite = true, partIndex = 1)
            .updated(first.copy(track = track.copy(sourceId = "BV1:6")))
        assertFalse(next.favorite)
        assertNull(next.partIndex)
    }

    @Test fun subtitlesRespectGapsAndBoundaries() {
        val lines = listOf(Caption(10, 20, "A"), Caption(30, 40, "B"))
        assertEquals(listOf(-1, 0, -1, 1, -1), listOf(0L, 10L, 20L, 30L, 40L).map(lines::activeAt))
    }
}
