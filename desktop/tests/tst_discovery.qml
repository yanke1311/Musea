import QtQuick
import QtQuick.Layouts
import QtTest
import "../qml" as Musea

TestCase {
    name: "DiscoveryGeometry"
    when: windowShown
    width: 1280
    height: 840

    GridLayout {
        id: grid
        width: 940
        columns: 3
        rowSpacing: 20
        Repeater {
            id: cards
            model: 6
            Musea.VideoCard {
                cardData: ({title: "测试视频 · 一段较长的文字", author: "UP 主", duration: "5:10"})
            }
        }
    }

    Musea.HomePage {
        id: home
        controller: QtObject {
            property bool biliActive: true
            property var discoveryRows: Array.from({length: 100}, (_, index) => ({
                title: "艺人"+index+"《歌曲"+index+"》现场", bvid: String(index), author: "上传者"+index, cover: ""
            }))
            property var relatedRows: []
            property var bundledPicks: []
            property string saved: "{}"
            function liveHistory() {return saved}
            function saveLiveHistory(value) {saved=value}
            // 只模拟引擎回执。选择规则由 core/src/home.rs 的测试覆盖。
            function selectFeed(json) {
                const input=JSON.parse(json)
                const history=input.history
                const prior=history.live || []
                const list=input.discovery.filter(r=>!prior.some(ids=>ids.includes(r.bvid)))
                const rows=list.slice(0,input.full?12:4)
                if (input.full) {history.live=[rows.map(r=>r.bvid),...prior].slice(0,5)}
                return JSON.stringify({rows,history})
            }
            function browseMusic(id,kind,key) {return ++refreshRequests}
            signal catalogReady(int request, string id, string kind, var rows, string error)
            property var favoriteIds: []
            property var firstPartIds: ({})
            function isFavorite(bvid, cid, ids, parts) { return false }
            property var artistRows: Array.from({length: 25}, (_, index) => ({
                name: "音乐人 " + index, tag: index === 24 ? "热门 · UP 主" : "精选"
            }))
            property bool busy: false
            property bool discoveryBusy: false
            property int refreshRequests: 0
            function refreshDiscovery() {
                refreshRequests++
                discoveryBusy = true
            }
            property string currentBvid: ""
            property int currentEntryId: 0
            property string discoveryError: ""
        }
        width: 1030
        height: 650
    }

    QtObject {
        id: themePrefs
        property string themeId: "mint"
        property bool lyricsVisible: true
        property bool reduceMotion: false
        property int lyricSizeIndex: 1
        property int cornerRadius: 18
        property int sidebarWidth: 240
        property int lyricOffsetMs: 0
        property int glassOpacity: 90
        property int fontScale: 100
        property bool dark: false
        property bool compactDensity: false
    }
    Binding { target: Musea.ThemePalette; property: "themeId"; value: themePrefs.themeId }
    Musea.Theme { id: activeTheme }
    Musea.TopBar {
        id: toolbar
        width: 800
        height: 64
        z: 1
        controller: home.controller
        onThemeSelected: themeId => themePrefs.themeId = themeId
    }
    Musea.SettingsDialog {
        id: settings
        preferences: themePrefs
        controller: QtObject {
            property var providers: [
                {id: "qqmusic", name: "QQ 音乐", enabled: true, signedIn: false, notice: "等待授权"},
                {id: "netease", name: "网易云音乐", enabled: true, signedIn: false, notice: "等待授权"},
                {id: "bilibili", name: "哔哩哔哩", enabled: true, signedIn: false, notice: ""}
            ]
            property var activeAccounts: []
            property string displayName: ""
            property string curatedMode: "light"
            property int playOrder: 0
            property bool canSetPlayOrder: true
            property real volume: 0.5
        }
    }

    QtObject {
        id: mockUpdates
        property int requests: 0
        property bool checking: false
        property string status: ""
        property string releaseNotes: ""
        property url releaseUrl: ""
        property string phase: ""
        property real progress: 0
        function download() { phase = "downloading" }
        function install() { phase = "installing" }
        function check() {
            requests++
            checking = true
            status = "正在检查更新…"
        }
    }

    Musea.MuseaDialog { id: plainDialog; title: "保存队列为歌单"; preferredWidth: 398 }

    Binding { target: Musea.ThemePalette; property: "cornerRadius"; value: themePrefs.cornerRadius }
    Binding { target: Musea.ThemePalette; property: "sidebarWidth"; value: themePrefs.sidebarWidth }

    function test_settingsControlsApplyImmediately() {
        settings.open()
        try {
            tryVerify(() => settings.opened)
            mouseClick(findChild(settings.contentItem, "settingsCategory-1"))
            const radius = findChild(settings.contentItem, "settingsRange-cornerRadius")
            tryVerify(() => radius.visible)
            radius.forceActiveFocus()
            keyClick(Qt.Key_Right)
            compare(themePrefs.cornerRadius, 19)
            compare(activeTheme.radiusCard, 19)
            const sidebar = findChild(settings.contentItem, "settingsRange-sidebarWidth")
            sidebar.forceActiveFocus()
            keyClick(Qt.Key_Right)
            compare(activeTheme.sidebarWidth, 242)
            mouseClick(findChild(settings.contentItem, "settingsCategory-2"))
            const offset = findChild(settings.contentItem, "settingsRange-lyricOffsetMs")
            tryVerify(() => offset.visible)
            offset.forceActiveFocus()
            keyClick(Qt.Key_Right)
            compare(themePrefs.lyricOffsetMs, 100)
            const reset = findChild(settings.contentItem, "resetLyricOffset")
            tryVerify(() => reset.visible && reset.enabled)
            reset.forceActiveFocus()
            keyClick(Qt.Key_Space)
            compare(themePrefs.lyricOffsetMs, 0)
        } finally {
            settings.close()
            themePrefs.cornerRadius = 18
            themePrefs.sidebarWidth = 240
            themePrefs.lyricOffsetMs = 0
        }
    }

    function test_signOutHidesCachedDiscoveryAndRestoresOnLogin() {
        const backend = home.controller
        const prior = visible
        visible = true
        try {
            backend.biliActive = false
            compare(home.featuredBatch.length, 0)
            compare(home.picks.length, 0)
            verify(findChild(home, "connectSource").visible)
        } finally {
            backend.biliActive = true
            tryVerify(() => home.featuredBatch.length > 0)
            visible = prior
        }
    }

    function test_settingsAccountKeepsNavigation() {
        settings.open()
        try {
            tryCompare(settings, "opened", true)
            for (let n of [3,4,1,4,3,0,2,6,5]) {
                const item = findChild(settings.contentItem, "settingsCategory-" + n)
                tryVerify(() => item && item.visible)
                mouseClick(item)
                compare(settings.section, n)
                verify(settings.opened)
            }
        } finally { settings.close() }
    }

    function test_settingsUpdateButtonShowsProgressAndReleaseLink() {
        settings.updates = mockUpdates
        settings.open()
        try {
            const about = findChild(settings.contentItem, "settingsCategory-6")
            tryVerify(() => about && about.visible)
            mouseClick(about)
            wait(120)
            const check = findChild(settings.contentItem, "checkForUpdates")
            const openRelease = findChild(settings.contentItem, "openUpdateRelease")
            const notes = findChild(settings.contentItem, "updateReleaseNotes")
            tryVerify(() => check.visible)
            verify(!openRelease.visible)
            mouseClick(check)
            compare(mockUpdates.requests, 1)
            verify(!check.enabled)
            mockUpdates.status = "发现新版本 1.10.0。"
            mockUpdates.releaseUrl = "https://github.com/yanke1311/Musea/releases/tag/v1.10.0"
            mockUpdates.releaseNotes = "测试版更新说明"
            mockUpdates.checking = false
            tryVerify(() => openRelease.visible)
            verify(notes.visible)
            verify(check.enabled)
            mockUpdates.phase = "available"
            compare(check.text, "立即更新")
            compare(check.emphasis, "primary")
            verify(openRelease.visible)
            mouseClick(check)
            mockUpdates.progress = 0.42
            compare(check.text, "下载中 42%")
            compare(check.fillProgress, 0.42)
            verify(!check.enabled)
            mockUpdates.phase = "failed"
            compare(check.text, "重试下载")
            verify(openRelease.visible)
            mouseClick(check)
            compare(mockUpdates.phase, "downloading")
            mockUpdates.phase = "ready"
            compare(check.text, Qt.platform.os === "osx" ? "打开 DMG" : "立即安装")
            mouseClick(check)
            compare(mockUpdates.phase, "installing")
        } finally {
            mockUpdates.phase = ""
            settings.close()
            settings.updates = null
        }
    }

    function test_batchesStayFullDuringBackgroundRefresh() {
        const priorVisible = visible
        visible = true
        const live = findChild(home, "liveFeed")
        const next = findChild(home, "nextFeatured")
        const backend = home.controller
        const original = backend.discoveryRows
        home.section = "live"
        try {
            tryCompare(live, "loading", false)
            tryCompare(live, "size", 12)
            wait(25)
            const recent = []
            for (let i=0; i<7; ++i) {
                next.clicked()
                compare(live.rows.length,12)
                const ids = live.rows.map(r=>r.bvid)
                verify(ids.every(id=>!recent.some(round=>round.includes(id))))
                recent.unshift(ids)
                recent.splice(5)
                compare(new Set(live.rows.map(r=>r.author)).size,12)
            }
            compare(JSON.parse(backend.saved).live.length,5)
            const prior = live.rows.map(r=>r.bvid)
            backend.discoveryRows = original.slice().reverse()
            compare(live.rows.map(r=>r.bvid),prior)
            backend.discoveryRows = []
            backend.relatedRows = original
            next.clicked()
            verify(live.loading)
            compare(live.rows.length,0)
            compare(live.displayRows.map(r=>r.bvid),prior)
            const id=live.pending.bilibili
            backend.catalogReady(id,"bilibili","live",[],"error")
            verify(!live.loading)
            compare(live.rows.map(r=>r.bvid),prior)
            backend.catalogReady(id,"bilibili","live",original,"")
            compare(live.rows.map(r=>r.bvid),prior)
        } finally {
            backend.discoveryRows=original
            backend.relatedRows=[]
            home.section="home"
            wait(25)
            visible = priorVisible
        }
    }

    Component {
        id: fallbackFixture
        Musea.LiveFeed {
            scope: "all"
            full: true
            waitingForDaily: false
            daily: [{title:"推荐甲",author:"艺人甲",provider:"qqmusic"}, {title:"推荐乙",author:"艺人乙",provider:"netease"}]
            controller: QtObject {
                property var musicSources: [{id:"qqmusic"},{id:"netease"}]
                property bool biliActive: true
                property var discoveryRows: []
                property var bundledPicks: []
                property int calls: 0
                property var queries: ({})
                function liveHistory() {return "{}"}
                function saveLiveHistory(value) {}
                function selectFeed(json) {
                    const input=JSON.parse(json)
                    const history=input.history
                    const rows=history.complete ? [] : input.pool.slice(0,12)
                    return JSON.stringify({rows,history:{complete:rows.length===12}})
                }
                function browseMusic(id,kind,key) {queries[id]=JSON.parse(key);return ++calls}
                signal catalogReady(int request,string id,string kind,var rows,string error)
            }
        }
    }
    function test_native_video_priority_and_audio_fill() {
        const prior = visible
        visible = true
        const feed = createTemporaryObject(fallbackFixture,this)
        try {
            tryVerify(() => feed.fetching)
            const api=feed.controller
            api.catalogReady(feed.pending.bilibili,"bilibili","live",[],"HTTP 412")
            for (const id of ["qqmusic","netease"]) {
                const rows = type => Array.from({length:9},(_,i) => ({
                    id:type+i, provider:id, key:id+":"+type+i, title:id+type+i+" (Live)",
                    cover:id+type+i,author:id+type+i
                }))
                api.catalogReady(feed.pending[id],id,"live",rows("audio"),"")
                api.catalogReady(feed.pending["mv:"+id],id,"liveVideos",rows("mv:"),"")
            }
            compare(feed.rows.length,12)
            verify(feed.rows.some(feed.isVideo))
            verify(feed.rows.some(r=>!feed.isVideo(r)))
        } finally {visible=prior}
    }

    function test_live_search_rejection_uses_both_signed_in_catalogs() {
        const prior = visible
        visible = true
        const feed = createTemporaryObject(fallbackFixture, this)
        try {
            tryVerify(() => feed.fetching)
            const api = feed.controller
            compare(api.queries.bilibili.songs[0].title,"推荐甲")
            compare(api.queries.qqmusic.songs.length,1)
            compare(api.queries.netease.songs[0].artist,"艺人乙")
            api.catalogReady(feed.pending.bilibili,"bilibili","live",[],"HTTP 412")
            for (const id of ["qqmusic","netease"]) {
                const items=Array.from({length:16},(_,i)=>({
                    provider:id, bvid:"", key:id+":"+i, author:"艺人"+i, title:"曲目"+i+" (Live)", cover:"cover"+i
                }))
                api.catalogReady(feed.pending[id],id,"live",items,"")
                api.catalogReady(feed.pending["mv:"+id],id,"liveVideos",[],"")
            }
            compare(feed.rows.length,12)
            verify(feed.rows.every(r => !feed.isVideo(r)))
            const shown=feed.rows.map(r=>r.key)
            feed.next()
            verify(!feed.pending.bilibili)
            for(let i=0;i<2;++i) for(const id of ["qqmusic","netease"]) {
                api.catalogReady(feed.pending[id],id,"live",[],"error")
                api.catalogReady(feed.pending["mv:"+id],id,"liveVideos",[],"error")
            }
            compare(feed.displayRows.map(r=>r.key),shown)
            verify(!!feed.notice)
        } finally {visible=prior}
    }

    function test_artistCardsRotateAndSearchTheDisplayedArtist() {
        const extras = findChild(home, "homeExtras")
        let query = ""
        const capture = keyword => query = keyword
        home.trySearch.connect(capture)
        try {
            home.dayNumber = 0
            compare(extras.artists.length, 25)
            compare(findChild(extras, "artistHeading").text, "音乐 UP 主")
            const next = findChild(extras, "nextArtistPage")
            verify(next)
            const first = findChild(extras, "artistTile")
            verify(first)
            compare(findChild(first, "artistTag").text, "精选")
            first.clicked()
            compare(query, first.modelData.name + " 音乐")
            compare(extras.artistStart, 0)
            for (const start of [6, 12, 18, 24, 0]) {
                next.clicked()
                compare(extras.artistStart, start)
                const tile = findChild(extras, "artistTile")
                compare(tile.modelData.name, "音乐人 " + start)
                compare(findChild(tile, "artistTag").text, start === 24 ? "热门 · UP 主" : "精选")
            }
            const previous = extras.letter.song
            extras.letterOffset++
            verify(extras.letter.song !== previous)
            verify(extras.letter.artist.length > 0)
        } finally {
            extras.artistOffset = 0
            extras.letterOffset = 0
            home.syncFeaturedDate()
            home.trySearch.disconnect(capture)
        }
    }

    function test_themeSwitchUpdatesTheSharedPalette() {
        settings.open()
        tryCompare(settings, "opened", true)
        try {
            compare(activeTheme.accent, Musea.ThemePalette.themes[0].accent)
            mouseClick(findChild(settings.contentItem, "settingsCategory-1"))
            wait(120)
            const options = findChild(settings.contentItem, "themeOptions")
            verify(options)
            const expected = ["ocean", "dusk", "amber"]
            for (let index = 0; index < expected.length; index++) {
                const button = options.itemAt(index + 1)
                verify(button)
                mouseClick(button)
                compare(themePrefs.themeId, expected[index])
                compare(activeTheme.accent, Musea.ThemePalette.themes[index + 1].accent)
                verify(button.checked)
            }
        } finally {
            themePrefs.themeId = "mint"
            settings.close()
        }
    }

    function test_toolbarThemeMenuSharesSelectionWithSettings() {
        const button = findChild(toolbar, "quickThemeButton")
        const menu = findChild(button, "quickThemeMenu")
        try {
            button.clicked()
            tryCompare(menu, "opened", true)
            compare(menu.count, Musea.ThemePalette.themes.length + 1)
            verify(menu.itemAt(0).checked)
            mouseClick(menu.itemAt(2))
            tryCompare(menu, "opened", false)
            compare(themePrefs.themeId, "dusk")
            compare(activeTheme.accent, Musea.ThemePalette.themes[2].accent)
            tryCompare(button, "activeFocus", true)
            settings.open()
            tryCompare(settings, "opened", true)
            verify(findChild(settings.contentItem, "themeOptions").itemAt(2).checked)
        } finally {
            settings.close()
            menu.close()
            themePrefs.themeId = "mint"
        }
    }

    function test_featuredRowAlignsAtBothWidths() {
        const reel = findChild(home, "featuredReel")
        const hero = findChild(home, "featuredHero")
        for (const width of [1030, 774]) {
            home.width = width
            tryCompare(reel, "width", width - 64)
            tryVerify(() => {
                const tile = findChild(home, "featuredTile")
                return tile && tile.height === hero.height && tile.width > 0
                    && Math.abs(hero.width - tile.width) <= 1 && hero.x + hero.width + 3 * (16 + tile.width) <= reel.width + 3
            })
            const tile = findChild(home, "featuredTile")
            compare(hero.y, tile.y)
            compare(hero.height, tile.height)
        }
    }

    function test_rowsDoNotOverlap() {
        for (const width of [720, 940]) {
            grid.width = width
            wait(50)
            const first = cards.itemAt(0)
            const next = cards.itemAt(3)
            verify(first.height > 80)
            verify(next.y >= first.y + first.height + grid.rowSpacing - 1)
            verify(first.contentItem.implicitHeight <= first.height)
        }
    }

    function test_letterPaperFillsSectionWidth() {
        const section = findChild(home, "homeLetter")
        const paper = findChild(section, "letterPaper")
        const originalWidth = home.width
        try {
            for (const width of [1030, 774]) {
                home.width = width
                tryVerify(() => {
                    const left = paper.mapToItem(section, 0, 0).x
                    return Math.abs(left) < 1 && Math.abs(paper.width - section.width) < 1
                        && paper.height < 240
                })
            }
        } finally {
            home.width = originalWidth
        }
    }

    /// 设置窗口：内容为外框边线留出同样的宽度，四周边框连续可见。
    function test_settingsContentKeepsTheFrameBorderVisible() {
        settings.open()
        try {
            tryVerify(() => settings.opened)
            const frame = settings.background.border.width
            compare(frame, 1)
            compare(settings.contentItem.x, frame)
            compare(settings.width - (settings.contentItem.x + settings.contentItem.width), frame)
            compare(settings.height - (settings.contentItem.y + settings.contentItem.height), frame)
            // 左侧导航与右侧内容之间不留缝。
            const [rail, pane] = settings.contentItem.children
            compare(rail.x + rail.width, pane.x)
            compare(rail.bottomLeftRadius, activeTheme.radiusLg - frame)
            compare(pane.bottomRightRadius, activeTheme.radiusLg - frame)
        } finally {
            settings.close()
        }
    }

    /// 四周边框像素连续：左右与底部的边线不能被内容背景盖住，应与顶边线一致。
    function test_settingsBorderPixelsAreContinuous() {
        settings.open()
        try {
            tryVerify(() => settings.opened)
            // Popup 不是 Item：抓取它的背景所在的容器，坐标即窗口内坐标。
            const shot = grabImage(settings.background.parent)
            compare(shot.width, settings.width)
            compare(shot.height, settings.height)
            const px = (x, y) => shot.pixel(x, y)
            const middle = Math.round((settings.header.height + settings.height) / 2)
            const top = px(Math.round(settings.width / 2), 0)
            compare(px(0, middle), top, "左边框应与顶边框同色")
            compare(px(settings.width - 1, middle), top, "右边框应与顶边框同色")
            compare(px(Math.round(settings.width / 2), settings.height - 1), top, "底边框应与顶边框同色")
            // 边线内侧紧邻的是内容背景，必须与边线可区分，否则说明边线被盖住了。
            verify(px(2, middle) !== top, "边线与内容背景不应同色")
            verify(px(settings.width - 3, middle) !== top, "边线与内容背景不应同色")
        } finally {
            settings.close()
        }
    }

    /// 设置窗口标题栏上下留白对称，图标与关闭按钮垂直居中。
    function test_settingsHeaderIsVerticallyCentred() {
        settings.open()
        try {
            tryVerify(() => settings.opened)
            compare(settings.headerTopPadding, 12)
            compare(settings.headerBottomPadding, 12)
            const header = settings.header
            const row = header.children[0]
            compare(row.y, settings.headerTopPadding)
            compare(header.height - (row.y + row.height), settings.headerBottomPadding)
            const close = row.children[row.children.length - 1]
            compare(close.height, 32)
            verify(Math.abs((row.y + close.y + close.height / 2) - header.height / 2) < 0.51, "关闭按钮应在标题栏垂直居中")
        } finally {
            settings.close()
        }
    }

    /// 其他公共弹窗保持原有标题栏留白。
    function test_plainDialogKeepsDefaultHeaderPaddings() {
        compare(plainDialog.headerTopPadding, 17)
        compare(plainDialog.headerBottomPadding, 0)
        plainDialog.open()
        try {
            tryVerify(() => plainDialog.opened)
            const row = plainDialog.header.children[0]
            compare(row.y, 17)
            compare(plainDialog.header.height, row.height + 17)
        } finally {
            plainDialog.close()
        }
    }
}
