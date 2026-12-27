import QtQuick
import QtQuick.Window
import QtTest
import QtMultimedia
import "../qml" as Musea

Item {
    id: tests
    width: 1280
    height: 840

    QtObject {
        id: playerStub
        property int currentEntryId: 1
        property string currentKey: "bilibili:BVTEST:34"
        property string currentBvid: "BVTEST"
        property var favoriteIds: []
        property var firstPartIds: ({})
        function isFavorite(bvid, cid, ids, parts) { return false }
        property string currentCid: ""
        property string videoPreviewError: ""
        property var videoRequests: []
        property QtObject videoPreview: QtObject {
            property bool ready: false
            function attachSink(sink) {}
        }
        function setVideoPreviewActive(active) { videoRequests.push(active) }
        property bool hasPrevious: true
        property bool hasNext: true
        property bool busy: false
        property bool subtitlesEnabled: false
        property bool subtitlesBusy: false
        property bool subtitleNeedsLogin: false
        property bool biliActive: true
        property string accountName: ""
        property string accountAvatar: ""
        property QtObject playlists: ListModel {}
        property var commentRequests: []
        property var partsRequests: []
        property var playedParts: []
        signal accountChanged()
        signal commentsAvailable(var request, var rows, var total, int next, string error)
        signal partsAvailable(var request, var video, var rows, string error)
        function inspectParts(bvid) { partsRequests.push(bvid); return partsRequests.length }
        function playPart(bvid, cid, page) { playedParts.push({bvid, cid, page}) }
        function loadComments(page, root) {
            commentRequests.push({page, root})
            return commentRequests.length
        }
        property string state: "paused"
        property string title: "现场音乐选集 · 当前曲目"
        property string artist: "演唱者"
        property string cover: ""
        property string coverThumbnail: ""
        property string message: ""
        property string loadingHint: ""
        /// 与桌面控制器一致：按钮显示的是播放意图，这里默认跟随模拟播放器的状态。
        property bool playIntent: media.playbackState === MediaPlayer.PlayingState
        property int recoveryDuration: 0
        property real volume: 0.4
        property int playOrder: 0
        property bool canSetPlayOrder: true
        property QtObject queue: ListModel {
            ListElement { entryId: 1; title: "音乐选集 · 第一首"; artist: "演唱者"; cover: "" }
        }
        property var lyricRows: []
        property string lyricStatus: ""
        property string subtitleLanguage: ""
        property int queueDuplicateCount: 0
        property int deduplicateRequests: 0
        property var searchRows: []
        property string searchError: ""
        property bool searchBusy: false
        property int searchPage: 1
        property bool searchHasMore: false
        property var searchPlays: []
        property var searchEnqueues: []
        property var seekRequests: []
        function currentQueueRow() {
            for (let index = 0; index < playerStub.queue.count; index++) {
                if (playerStub.queue.get(index).entryId === playerStub.currentEntryId) return index
            }
            return -1
        }
        function removeQueueDuplicates() { deduplicateRequests++ }
        function playResult(bvid) { searchPlays.push(bvid) }
        function enqueueVideo(bvid) { searchEnqueues.push(bvid) }
        function seek(position) { seekRequests.push(position) }
        property int playRequests: 0
        function togglePlay() { playRequests++ }
        property QtObject media: QtObject {
            property real position: 15000
            property real duration: 60000
            property bool seekable: true
            property int playbackState: MediaPlayer.PausedState
        }
    }

    Musea.ImmersivePage {
        id: stage
        width: tests.width
        height: tests.height
        controller: playerStub
    }

    Musea.PlayerBar {
        id: bar
        width: tests.width
        height: expanded ? 96 : 84
        controller: playerStub
        motionEnabled: false
    }

    Musea.FloatingLyricsWindow {
        id: overlay
        visible: false
        line: stage.desktopText
        status: playerStub.lyricRows.length ? "" : stage.emptyStatus
        typography: stage.lyricTypography
        motionEnabled: false
    }

    Musea.QueueView {
        id: queue
        width: 320
        height: 450
        visible: false
        controller: playerStub
    }

    Component {
        id: commentsFixture
        Musea.CommentsView { width: 350; height: 480; controller: playerStub; panelOpen: true }
    }

    Component {
        id: sidebarFixture
        Musea.Sidebar { width: 240; height: 620; controller: playerStub }
    }

    Component { id: rowFixture; Musea.CommentRow { width: 338 } }
    Component { id: searchFixture; Musea.SearchPage { width: 550; height: 460; controller: playerStub } }
    Component {
        id: partsFixture
        Item {
            width: 370
            height: 460
            Musea.PartsView { objectName: "partsView"; anchors.fill: parent; controller: playerStub }
        }
    }

    TestCase {
        name: "PlayerLayout"
        when: windowShown

        function test_partsLocateCurrentAndIgnoreStaleResponses() {
            const fixture = createTemporaryObject(partsFixture, tests)
            const pane = findChild(fixture, "partsView")
            const list = findChild(pane, "partEntries")
            playerStub.currentBvid = "BVTEST"
            playerStub.currentCid = "34"
            playerStub.partsRequests = []
            playerStub.playedParts = []
            pane.inspect("BVOTHER", "另一个选集")
            pane.inspect("BVTEST", "现场音乐选集")
            playerStub.partsAvailable(1, {}, [{cid: "34", name: "过期选集", duration: 70}], "")
            compare(list.count, 0)

            const rows = Array.from({length: 40}, (_, index) => ({cid: String(index + 1), name: "曲目 " + (index + 1), duration: 184}))
            playerStub.partsAvailable(2, {title: "现场音乐选集"}, rows, "")
            tryCompare(list, "count", 40)
            compare(pane.activeIndex, 33)
            tryCompare(list, "currentIndex", 33)
            tryVerify(() => {
                const item = list.currentItem
                if (!item || list.height === 0) return false
                const y = item.mapToItem(list, 0, 0).y
                return y >= 0 && y + item.height <= list.height
            })
            list.forceActiveFocus()
            keyClick(Qt.Key_Down)
            compare(list.currentIndex, 34)
            keyClick(Qt.Key_Return)
            compare(playerStub.playedParts, [{bvid: "BVTEST", cid: "35", page: 35}])
            pane.locateCurrent()
            compare(list.currentIndex, 33)
            playerStub.currentCid = ""
        }

        function test_browsingCapsuleAndFlightEndpoint() {
            const capsule = findChild(bar, "playbackCapsule")
            bar.browsingLeft = 240
            bar.x = bar.browsingLeft
            bar.width = 1024 - bar.x
            try {
                tryCompare(capsule, "width", 752)
                compare(capsule.x, 16)
                compare(bar.coverAnchor.mapToItem(tests, 0, 0).x, bar.restingCoverRect.x)
                compare(bar.coverAnchor.mapToItem(tests, 0, 0).y, bar.restingCoverRect.y)
                tryVerify(() => findChild(bar, "seekSlider").width > 100)
                bar.width = 1600 - bar.x
                tryCompare(capsule, "width", 1328)
                const resting = bar.restingCoverRect
                bar.stageBlend = 1
                bar.expanded = true
                bar.x = 0
                bar.width = 1600
                bar.y = -12 // Keep the footer's bottom fixed as its height increases.
                tryCompare(capsule, "width", 1120)
                compare(bar.restingCoverRect, resting)
            } finally {
                bar.stageBlend = 0
                bar.expanded = false
                bar.browsingLeft = 0
                bar.x = 0
                bar.y = 0
                bar.width = tests.width
            }
        }

        function test_sidebarFooterActions() {
            const sidebar = createTemporaryObject(sidebarFixture, tests)
            const footer = findChild(sidebar, "sidebarFooter")
            const settings = findChild(footer, "sidebarSettings")
            const account = findChild(footer, "sidebarPlugins")
            tryVerify(() => settings.width > 0 && account.x >= settings.x + settings.width)
            compare(settings.y, account.y)
            compare(footer.mapToItem(sidebar, 0, footer.height).y, sidebar.height - 12)
            const actions = []
            sidebar.showSettings.connect(source => actions.push(source))
            sidebar.showPlugins.connect(source => actions.push(source))
            mouseClick(settings)
            mouseClick(account)
            compare(actions, [settings, account])
        }

        function test_playGlyphCentred_data() {
            return [{tag: "default", width: 1280, expanded: false}, {tag: "minimum", width: 1024, expanded: true}]
        }

        function test_playGlyphCentred(row) {
            bar.width = row.width
            bar.expanded = row.expanded
            const button = findChild(bar, "playToggle")
            const glyph = findChild(button, "playGlyph")
            tryVerify(() => Math.abs(glyph.mapToItem(button, glyph.width / 2, glyph.height / 2).x - button.width / 2) < 1)
            compare(glyph.mapToItem(button, glyph.width / 2, glyph.height / 2).y, button.height / 2)
            verify(findChild(bar, "seekSlider").width > 200)

            const frame = grabImage(bar)
            const center = button.mapToItem(bar, button.width / 2, button.height / 2)
            // On Qt's software backend grabImage can report logical dimensions while its pixels still use screen DPR.
            const scale = Math.max(frame.width / bar.width, bar.Screen.devicePixelRatio)
            const centerX = center.x * scale
            const centerY = center.y * scale
            const radius = button.width * scale / 4
            let ink = 0, xTotal = 0, yTotal = 0
            for (let y = Math.floor(centerY - radius); y < centerY + radius; ++y) {
                for (let x = Math.floor(centerX - radius); x < centerX + radius; ++x) {
                    if (frame.red(x, y) > 89) continue
                    ink += 1
                    xTotal += x + 0.5
                    yTotal += y + 0.5
                }
            }
            verify(ink > 10, "播放按钮应渲染出实心图形")
            verify(Math.abs(xTotal / ink - centerX) < 1.4 * scale)
            verify(Math.abs(yTotal / ink - centerY) < 1.4 * scale)
        }

        function test_immersiveTransportReclaimsCoverSpace() {
            bar.width = 1040 // 1280 window minus the browsing sidebar
            bar.expanded = false
            bar.stageBlend = 0
            const play = findChild(bar, "playToggle")
            const seek = findChild(bar, "seekSlider")
            tryVerify(() => bar.coverAnchor.visible)
            // Let Qt Quick Layouts finish applying the new width before recording
            // the baseline. A render pass may take longer on a busy CI runner.
            verify(waitForRendering(bar))
            wait(50)
            let previousX = play.mapToItem(bar, 0, 0).x
            let previousSeekWidth = seek.width
            tryVerify(() => {
                const x = play.mapToItem(bar, 0, 0).x
                const seekWidth = seek.width
                const stable = Math.abs(x - previousX) < 0.01
                    && Math.abs(seekWidth - previousSeekWidth) < 0.01
                previousX = x
                previousSeekWidth = seekWidth
                return stable
            })
            const originalX = play.mapToItem(bar, 0, 0).x
            const originalSeekWidth = seek.width
            try {
                bar.expanded = true
                bar.stageBlend = 1
                bar.width = 1280
                tryVerify(() => !bar.coverAnchor.visible && play.mapToItem(bar, 0, 0).x < originalX - 60)
                tryVerify(() => seek.width > originalSeekWidth + 60)
            } finally {
                bar.width = 1040
                bar.stageBlend = 0
                bar.expanded = false
            }
            tryVerify(() => bar.coverAnchor.visible && Math.abs(play.mapToItem(bar, 0, 0).x - originalX) < 1)
        }

        function test_seekAvailableDuringReload() {
            const seek = findChild(bar, "seekSlider")
            playerStub.media.seekable = false
            playerStub.recoveryDuration = 90000
            try {
                compare(seek.enabled, true)
                compare(seek.to, 90000)
                playerStub.recoveryDuration = 0
                compare(seek.enabled, false)
            } finally {
                playerStub.recoveryDuration = 0
                playerStub.media.seekable = true
            }
        }

        function test_seekCommitsOnce() {
            const seek = findChild(bar, "seekSlider")
            playerStub.seekRequests = []
            mousePress(seek, seek.width / 2, seek.height / 2)
            verify(seek.pressed)
            mouseMove(seek, seek.width * 0.7, seek.height / 2, 30, Qt.LeftButton)
            playerStub.media.position = 16500
            compare(playerStub.seekRequests.length, 0)
            mouseRelease(seek, seek.width * 0.7, seek.height / 2)
            compare(playerStub.seekRequests.length, 1)
            verify(playerStub.seekRequests[0] > 39000 && playerStub.seekRequests[0] < 45000)
        }

        function test_queueStartsBelowNowPlayingCard() {
            const entries = findChild(queue, "queueEntries")
            playerStub.currentEntryId = 0
            queue.visible = true
            tryVerify(() => entries.itemAtIndex(0) !== null && entries.y > 0 && entries.y < 60)
            const rowStart = entries.y
            playerStub.currentEntryId = 1
            tryVerify(() => entries.y >= rowStart + 78)
            compare(entries.itemAtIndex(0).mapToItem(queue, 0, 0).y, entries.y)
            queue.visible = false
        }

        function test_queueLocatesExactEntryAndConfirmsCleanup() {
            const entries = findChild(queue, "queueEntries")
            for (let id = 2; id <= 40; id++) {
                playerStub.queue.append({entryId: id, title: "音乐选集 · 第一首", artist: "演唱者", cover: ""})
            }
            try {
                playerStub.currentEntryId = 35
                playerStub.queueDuplicateCount = 39
                playerStub.deduplicateRequests = 0
                queue.visible = true
                tryCompare(entries, "currentIndex", 34)
                entries.positionViewAtBeginning()
                mouseClick(findChild(queue, "queueLocateCurrent"))
                tryVerify(() => {
                    const item = entries.itemAtIndex(34)
                    if (!item || !item.highlighted) return false
                    const y = item.mapToItem(entries, 0, 0).y
                    return y >= 0 && y + item.height <= entries.height
                })
                const cleanup = findChild(queue, "queueDuplicates")
                const dialog = findChild(queue, "queueDeduplicateDialog")
                mouseClick(cleanup)
                tryCompare(dialog, "opened", true)
                dialog.reject()
                compare(playerStub.deduplicateRequests, 0)
                mouseClick(cleanup)
                tryCompare(dialog, "opened", true)
                dialog.accept()
                compare(playerStub.deduplicateRequests, 1)
            } finally {
                queue.visible = false
                playerStub.queue.remove(1, 39)
                playerStub.currentEntryId = 1
                playerStub.queueDuplicateCount = 0
            }
        }

        function test_searchMenuKeepsSecondaryActionsSeparateFromPlay() {
            playerStub.searchRows = [{bvid: "BVTEST", title: "现场演出", author: "演唱者", duration: "4:34"}]
            playerStub.searchPlays = []
            playerStub.searchEnqueues = []
            const page = createTemporaryObject(searchFixture, tests)
            const entries = findChild(page, "searchEntries")
            const requested = []
            page.showParts.connect((id, title, source) => requested.push({id, title, source}))
            tryVerify(() => entries.itemAtIndex(0) !== null)
            const row = entries.itemAtIndex(0)
            const more = findChild(row, "searchRowActions")
            const inspect = findChild(row, "searchInspectParts")
            mouseClick(more)
            tryVerify(() => inspect.visible)
            mouseClick(inspect)
            compare(requested.length, 1)
            compare(requested[0].id, "BVTEST")
            compare(requested[0].source, more)
            compare(playerStub.searchPlays, [])
            mouseClick(more)
            const enqueue = findChild(row, "searchEnqueue")
            tryVerify(() => enqueue.visible)
            mouseClick(enqueue)
            compare(playerStub.searchEnqueues, ["BVTEST"])
            compare(playerStub.searchPlays, [])
            mouseClick(row, row.width / 2, row.height / 2)
            compare(playerStub.searchPlays, ["BVTEST"])
            playerStub.searchRows = []
        }

        function test_lyricsFollowAndReturn() {
            playerStub.lyricRows = Array.from({length: 25}, (_, index) => ({ms: index * 1000, text: "同步歌词 " + index}))
            const lyrics = findChild(stage, "lyricsView")
            playerStub.media.position = 2600
            tryCompare(lyrics, "currentIndex", 2)
            playerStub.media.position = 12600
            tryCompare(lyrics, "currentIndex", 12)
            compare(lyrics.preferredHighlightBegin, (lyrics.height - stage.lyricLineHeight - 16) / 2)
            tryVerify(() => Math.abs(lyrics.currentItem.y - lyrics.contentY - lyrics.preferredHighlightBegin) < 5)
            mouseWheel(lyrics, lyrics.width / 2, lyrics.height / 2, 0, -120)
            tryCompare(stage, "browsingLyrics", true)
            playerStub.media.position = 18000
            compare(lyrics.currentIndex, 12)
            tryCompare(lyrics, "currentIndex", 18, 4000)
            stage.lyricsVisible = false
            verify(!lyrics.visible)
            stage.lyricsVisible = true
        }

        function test_lyricTapSeeksWithOffset() {
            const lyrics = findChild(stage, "lyricsView")
            const offset = Musea.ThemePalette.lyricOffsetMs
            try {
                Musea.ThemePalette.lyricOffsetMs = 350
                playerStub.lyricRows = [{ms: 1000, text: "起句"}, {ms: 4000, text: "下一句"}]
                playerStub.media.position = 1500
                playerStub.seekRequests = []
                playerStub.playRequests = 0
                stage.followCurrentLine()
                tryVerify(() => !!lyrics.itemAtIndex(1))
                const next = lyrics.itemAtIndex(1)
                mouseClick(next, 20, next.height / 2)
                compare(playerStub.seekRequests, [4350])
                compare(playerStub.playRequests, 0)
                stage.seekToLyric(0, true)
                compare(playerStub.seekRequests, [4350, 1350])
                compare(playerStub.playRequests, 1)
                playerStub.playIntent = true
                stage.seekToLyric(0, true)
                compare(playerStub.playRequests, 1, "恢复中已有播放意图，歌词跳转不能把它反转")
            } finally {
                playerStub.playIntent = Qt.binding(() => playerStub.media.playbackState === MediaPlayer.PlayingState)
                Musea.ThemePalette.lyricOffsetMs = offset
            }
        }

        function test_mv_uses_embedded_video_without_subtitle_or_bili_requests() {
            const originalKey = playerStub.currentKey
            const originalBvid = playerStub.currentBvid
            try {
                playerStub.currentBvid = ""
                playerStub.videoRequests = []
                playerStub.currentKey = "netease:mv:42"
                verify(stage.platformVideo)
                verify(stage.videoMode)
                verify(findChild(stage,"relatedVideo").visible)
                const toggle = findChild(stage,"videoToggle")
                verify(toggle.visible)
                playerStub.videoPreview.ready = true
                verify(stage.videoReady)
                toggle.clicked()
                verify(!stage.videoReady)
                toggle.clicked()
                verify(stage.videoReady)
                compare(playerStub.videoRequests.length,0)
                playerStub.currentKey = "netease:42"
                verify(!stage.videoMode)
                verify(!toggle.visible)
            } finally {
                playerStub.videoPreview.ready = false
                playerStub.currentKey = originalKey
                playerStub.currentBvid = originalBvid
            }
        }

        function test_music_sources_and_desktop_lyrics_follow_seek() {
            const originalKey = playerStub.currentKey
            const originalBvid = playerStub.currentBvid
            const originalExpanded = bar.expanded
            const originalRows = playerStub.lyricRows
            const originalStatus = playerStub.lyricStatus
            const caption = findChild(overlay.contentItem,"floatingCaption")
            try {
                bar.expanded = true
                playerStub.currentBvid = ""
                playerStub.currentKey = "netease:42"
                playerStub.lyricStatus = ""
                playerStub.lyricRows = []
                compare(stage.sourceName, "网易云音乐")
                verify(!stage.emptyStatus.includes("B 站"))
                verify(!findChild(stage,"videoToggle").visible)
                verify(!findChild(bar,"subtitleToggle").visible)
                playerStub.lyricRows = [{ms:1000,endMs:2500,text:"甲",translation:"A"},{ms:4000,endMs:6000,text:"乙"}]
                overlay.show()
                playerStub.media.position = 1300
                tryCompare(caption,"text","甲\nA")
                compare(stage.activeText,"甲")
                playerStub.media.position = 4800
                tryCompare(caption,"text","乙")
                playerStub.media.position = 3000
                tryCompare(caption,"text","")
                playerStub.media.position = 1800
                tryCompare(caption,"text","甲\nA")
                playerStub.currentKey = "qqmusic:42"
                playerStub.lyricRows = [{ms:0,endMs:5000,text:"丙"}]
                compare(stage.sourceName, "QQ 音乐")
                tryCompare(caption,"text","丙")
                playerStub.lyricRows = []
                playerStub.lyricStatus = "当前版本暂无同步歌词"
                tryCompare(caption,"text",playerStub.lyricStatus)
            } finally {
                overlay.hide()
                tests.Window.window.requestActivate()
                tryVerify(() => tests.Window.window.active)
                playerStub.currentKey = originalKey
                playerStub.currentBvid = originalBvid
                playerStub.lyricRows = originalRows
                playerStub.lyricStatus = originalStatus
                bar.expanded = originalExpanded
            }
        }

        function test_subtitleStopsAtCueEnd() {
            playerStub.lyricRows = [{ms: 1000, endMs: 2000, text: "歌词"}]
            playerStub.media.position = 1500
            compare(stage.activeLine, 0)
            compare(stage.activeText, "歌词")
            playerStub.media.position = 2000
            compare(stage.activeText, "")
            compare(stage.activeLine, -1)
        }

        function test_immersiveVideoStaysAboveTransportAndReleasesOnExit() {
            stage.width = 1024
            stage.height = 680
            stage.motionEnabled = false
            playerStub.videoRequests = []
            const toggle = findChild(stage, "videoToggle")
            const video = findChild(stage, "immersiveVideoFrame")
            mouseClick(toggle)
            compare(playerStub.videoRequests, [true])
            verify(!video.visible)

            playerStub.videoPreview.ready = true
            verify(video.visible)
            verify(video.x > stage.width * 0.54)
            verify(video.y + video.height < stage.height - stage.footerHeight)
            verify(toggle.y + toggle.height < stage.height - stage.footerHeight)
            stage.panelInset = 402
            verify(video.x + video.width < stage.compositionWidth)
            compare(stage.lyricSize, 19)
            stage.panelInset = 0

            stage.previewAvailable = false
            compare(playerStub.videoRequests, [true, false])
            verify(!video.visible)
            stage.videoMode = false
            playerStub.videoPreview.ready = false
            stage.previewAvailable = true
            stage.motionEnabled = true
            stage.width = tests.width
            stage.height = tests.height
        }

        function test_longCommentExpandsWithinItsRow() {
            const row = createTemporaryObject(rowFixture, tests, {comment: {
                id: "33", author: "用户", text: "一条较长的评论。".repeat(35), createdAt: 1620000000, likes: 3, replies: 6
            }})
            const body = findChild(row, "commentBody")
            tryCompare(body, "truncated", true)
            const foldedHeight = row.implicitHeight
            row.expanded = true
            tryCompare(body, "truncated", false)
            tryVerify(() => row.implicitHeight > foldedHeight)
        }

        function test_lyricFontsAndFadeKeepRowGeometry() {
            const typography = stage.lyricTypography
            tryCompare(typography, "ready", true)
            const chinese = typography.familyFor("春秋", "ai-zh")
            const japanese = typography.familyFor("夏休", "ja-JP")
            verify(chinese !== japanese)
            compare(typography.familyFor("初めての夏", ""), japanese)
            playerStub.subtitleLanguage = "ai-ja"
            playerStub.lyricRows = [{ms: 0, text: "夏休".repeat(30)}, {ms: 2000, text: "初めての夏"}]
            playerStub.media.position = 1000
            const lyrics = findChild(stage, "lyricsView")
            tryCompare(lyrics, "currentIndex", 0)
            const first = lyrics.itemAtIndex(0)
            tryCompare(first, "emphasis", 1)
            compare(first.typeFamily, japanese)
            const originalHeight = first.height
            const line = first.children.find(child => child.text === first.modelData.text)
            verify(line !== undefined)
            const wrappedLines = line.lineCount
            verify(wrappedLines > 1)
            verify(line.scale > 1 && line.width * line.scale <= first.width + 0.5)
            compare(line.opacity, 1)

            playerStub.media.position = 2500
            tryVerify(() => first.emphasis > 0 && first.emphasis < 1)
            compare(first.height, originalHeight)
            tryCompare(first, "emphasis", 0)
            compare(first.height, originalHeight)
            compare(line.lineCount, wrappedLines)
            compare(line.scale, 1)
            verify(line.opacity > 0 && line.opacity < 1)

            stage.motionEnabled = false
            playerStub.media.position = 1000
            compare(first.emphasis, 1)
            compare(first.height, originalHeight)
            stage.motionEnabled = true
            playerStub.subtitleLanguage = ""
        }

        function test_commentsRejectPreviousVideoAndAppendPages() {
            playerStub.commentRequests = []
            const panel = createTemporaryObject(commentsFixture, tests)
            compare(playerStub.commentRequests[0].page, 1)
            playerStub.currentBvid = "BVOTHER"
            playerStub.commentsAvailable(1, [{id: "9", text: "上一首"}], 1, 0, "")
            compare(panel.rows.length, 0)
            const first = {id: "12", text: "第一页", author: "A", replies: 0, likes: 0}
            const second = {id: "13", text: "第二页", author: "B", replies: 0, likes: 0}
            playerStub.commentsAvailable(2, [first], 2, 2, "")
            panel.requestPage(panel.nextPage)
            compare(playerStub.commentRequests[2].page, 2)
            playerStub.commentsAvailable(3, [first, second], 2, 0, "")
            compare(panel.rows.map(row => row.id), ["12", "13"])
        }

        /// 恢复期间按钮显示播放意图，而不是播放器的真实状态：用户此时点暂停，恢复完成后保持暂停。
        function test_playButtonFollowsIntentDuringRecovery() {
            const glyph = findChild(bar, "playGlyph")
            const button = findChild(bar, "playToggle")
            // 出错后播放器可能仍停在 Playing，但用户已选择暂停。
            playerStub.media.playbackState = MediaPlayer.PlayingState
            playerStub.playIntent = false
            compare(glyph.name, "play")
            compare(button.Accessible.name, "播放")
            // 选择继续播放：恢复完成前就显示暂停，点击可再次改为暂停。
            playerStub.playIntent = true
            compare(glyph.name, "pause")
            compare(button.Accessible.name, "暂停")
            playerStub.playIntent = false
            compare(glyph.name, "play")
            playerStub.media.playbackState = MediaPlayer.PausedState
            playerStub.playIntent = false
        }

        /// 加载较久时在曲目信息下方显示加载/恢复提示；失败时同一位置显示用户可理解的错误。
        function test_hintAndFailureMessageOccupyTheCaptionSlot() {
            const hint = findChild(bar, "playerHint")
            const error = findChild(bar, "playerError")
            verify(hint && error)
            playerStub.state = "loading"
            playerStub.loadingHint = "正在恢复播放…"
            compare(hint.visible, true)
            compare(hint.text, "正在恢复播放…")
            compare(error.visible, false)
            // 恢复成功后提示消失，不残留。
            playerStub.loadingHint = ""
            compare(hint.visible, false)
            playerStub.state = "failed"
            playerStub.message = "音源暂不可用，请重试"
            compare(error.visible, true)
            compare(error.text, "音源暂不可用，请重试")
            // 失败状态下即使提示未清也不显示，避免两行文字叠加。
            playerStub.loadingHint = "正在加载…"
            compare(hint.visible, false)
            playerStub.loadingHint = ""
            playerStub.message = ""
            playerStub.state = "paused"
        }
    }
}
