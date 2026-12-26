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
            property var discoveryRows: Array.from({length: 8}, (_, index) => ({
                title: "音乐视频 " + index, bvid: String(index), author: "演唱者", cover: ""
            }))
            property var relatedRows: []
            property var bundledPicks: []
            function homeBatch(current) {
                const rows = discoveryRows.concat(bundledPicks)
                    .filter(row => !current.some(old => old.bvid === row.bvid)).slice(0, 6)
                return {rows, recent: rows.map(row => row.bvid)}
            }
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

    function test_settingsUpdateButtonShowsProgressAndReleaseLink() {
        settings.updates = mockUpdates
        settings.open()
        try {
            const about = findChild(settings.contentItem, "settingsCategory-3")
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
        const controller = home.controller
        const original = controller.discoveryRows
        try {
            controller.discoveryBusy = false
            controller.refreshRequests = 0
            home.prefetchBudget = 2
            home.heldBatch = original.slice(0, 6)
            controller.discoveryRows = [original[0]]
            controller.bundledPicks = Array.from({length: 20}, (_, index) => ({
                title: "内置视频 " + index, bvid: "bundled-" + index, author: "演唱者", cover: ""
            }))
            const next = findChild(home, "nextFeatured")
            compare(home.featured.bvid, original[0].bvid)
            verify(home.onlineReserve < home.batchSize * 2)
            const prefetch = Array.from(home.data).find(object => object.interval === 4000)
            verify(prefetch)
            prefetch.triggered()
            compare(controller.refreshRequests, 1)
            verify(controller.discoveryBusy)
            for (let index = 0; index < 8; index++) {
                const previous = home.featuredBatch.map(row => row.bvid)
                next.clicked()
                compare(home.featuredBatch.length, 6)
                verify(home.featuredBatch.every(row => !previous.includes(row.bvid)))
                compare(next.text, "换一批")
            }
            controller.discoveryRows = [original[0], { bvid: "new", title: "新发现", author: "演唱者", cover: "" }]
            controller.discoveryBusy = false
            next.clicked()
            compare(home.featured.bvid, "new")
        } finally {
            controller.discoveryRows = original
            controller.bundledPicks = []
            controller.discoveryBusy = false
            controller.refreshRequests = 0
            home.heldBatch = original.slice(0, 6)
            home.prefetchBudget = 0
        }
    }

    function test_artistCardsRotateAndSearchTheDisplayedArtist() {
        const extras = findChild(home, "homeExtras")
        let query = ""
        const capture = keyword => query = keyword
        home.trySearch.connect(capture)
        try {
            home.dayNumber = 0
            compare(extras.artists.length, 25)
            compare(findChild(extras, "artistHeading").text, "找艺人与音乐 UP 主")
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
                    && hero.x + hero.width + 3 * (16 + tile.width) <= reel.width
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
