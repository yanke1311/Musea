import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Effects
import QtQuick.Shapes
import QtCore as Core

ApplicationWindow {
    id: root
    required property QtObject player
    required property url configDir
    property QtObject updates: null
    visible: player.playbackRestored
    flags: Qt.platform.os === "osx" ? Qt.Window | Qt.ExpandedClientAreaHint | Qt.NoTitleBarBackgroundHint
        : clientCaption ? Qt.Window | Qt.FramelessWindowHint | Qt.WindowSystemMenuHint | Qt.WindowMinMaxButtonsHint | Qt.WindowCloseButtonHint
        : Qt.Window
    title: "幕声 Musea"
    width: 1280
    height: 840
    minimumWidth: 1024
    minimumHeight: 680
    topPadding: Qt.platform.os === "osx" || clientCaption ? 0 : SafeArea.margins.top
    color: theme.bgWindow
    font.family: Qt.platform.os === "osx" ? "PingFang SC" : Qt.platform.os === "windows" ? "Microsoft YaHei UI" : Qt.application.font.family
    font.pixelSize: theme.body
    font.letterSpacing: 0

    Theme { id: theme }

    palette.window: theme.bgWindow
    palette.windowText: theme.text1
    palette.base: theme.bgContent
    palette.text: theme.text1
    palette.button: theme.bgContent
    palette.buttonText: theme.text1
    palette.highlight: theme.accent
    palette.highlightedText: theme.text1
    palette.mid: theme.divider

    property var pageHistory: ["home"]
    property int pageIndex: 0
    readonly property string page: pageHistory[pageIndex]
    readonly property bool clientCaption: Qt.platform.os === "windows" || Qt.platform.os === "linux"
    readonly property bool captionVisible: clientCaption && visibility !== Window.FullScreen
    readonly property int captionHeight: captionVisible ? 34 : 0
    readonly property int resizeBorder: 5
    readonly property int resizeCorner: 8
    readonly property int titleInset: Qt.platform.os === "osx" ? Math.max(28, SafeArea.margins.top) : 0
    readonly property bool sidePanelDocked: sidePanel.visible && !immersive && width >= 1200
    property bool immersive: false
    property bool floatingLyrics: false
    property real reveal: 0
    Core.Settings {
        id: updatePreferences
        location: root.configDir.toString() + "/updates.ini"
        property string checkedDay: ""
        property string availableFor: ""
    }
    Timer {
        interval: 5000
        running: root.visible && !!root.updates
        onTriggered: {
            if (updatePreferences.checkedDay !== Qt.formatDate(new Date(), "yyyy-MM-dd")
                    && !root.updates.checking && !root.updates.phase)
                root.updates.check()
        }
    }
    Connections {
        target: root.updates
        function onStatusChanged() {
            if (root.updates.checking) {
                updatePreferences.checkedDay = Qt.formatDate(new Date(), "yyyy-MM-dd")
            } else if (root.updates.releaseUrl.toString().includes("/releases/tag/")) {
                updatePreferences.availableFor = Qt.application.version
            } else if (!root.updates.releaseUrl.toString()) {
                updatePreferences.availableFor = ""
            }
        }
    }
    Core.Settings {
        id: preferences
        location: root.configDir.toString() + "/appearance.ini"
        property bool lyricsVisible: true
        property bool aiEnabled: false
        property bool reduceMotion: false
        property bool immersiveCaption: true
        property int lyricSizeIndex: 1
        property string themeId: "mint"
        property string customAccent: "#10ce66"
        property int cornerRadius: 18
        property int sidebarWidth: 240
        property int glassOpacity: 90
        property int fontScale: 100
        property bool dark: false
        property bool compactDensity: false
        property int lyricOffsetMs: 0
    }
    Core.Settings {
        id: searchPreferences
        location: root.configDir.toString() + "/search.ini"
        property string recentSearchesJson: "[]"
        readonly property var recentSearches: {
            try {
                const terms = JSON.parse(recentSearchesJson)
                return Array.isArray(terms) ? terms.filter(term => typeof term === "string").slice(0, 8) : []
            } catch (e) {
                return []
            }
        }
    }
    Binding { target: ThemePalette; property: "reduceMotion"; value: preferences.reduceMotion }
    Binding { target: ThemePalette; property: "dark"; value: preferences.dark }
    Binding { target: ThemePalette; property: "themeId"; value: preferences.themeId }
    Binding { target: ThemePalette; property: "customAccent"; value: preferences.customAccent }
    Binding { target: ThemePalette; property: "cornerRadius"; value: preferences.cornerRadius }
    Binding { target: ThemePalette; property: "sidebarWidth"; value: preferences.sidebarWidth }
    Binding { target: ThemePalette; property: "glassOpacity"; value: preferences.glassOpacity }
    Binding { target: ThemePalette; property: "fontScale"; value: preferences.fontScale }
    Binding { target: ThemePalette; property: "compactDensity"; value: preferences.compactDensity }
    Binding { target: ThemePalette; property: "lyricOffsetMs"; value: preferences.lyricOffsetMs }
    Behavior on reveal {
        enabled: !preferences.reduceMotion
        NumberAnimation { duration: root.immersive ? 320 : 280; easing.type: root.immersive ? Easing.OutCubic : Easing.InOutCubic }
    }
    function showImmersive(value) {
        immersive = value
        reveal = value ? 1 : 0
        if (value) immersivePage.focusCollapse()
        else playerBar.coverAnchor.forceActiveFocus()
    }

    Component.onCompleted: {
        player.setSubtitlesEnabled(preferences.aiEnabled)
    }

    function navigate(destination) {
        if (page === destination) return
        pageHistory = pageHistory.slice(0, pageIndex + 1).concat(destination)
        pageIndex += 1
    }

    function submitSearch(text) {
        const keyword = text.trim()
        if (!keyword || !player.activeAccounts.length) return
        topBar.searchText = keyword
        searchPage.blankQuery = false
        searchPage.recordSearch(keyword)
        navigate("search")
        player.searchVideos(keyword, searchPage.scope)
    }

    function toggleSidePanel(mode) {
        if (sidePanel.visible && sidePanel.mode === mode) {
            sidePanel.close()
        } else {
            sidePanel.mode = mode
            sidePanel.open()
        }
    }

    function inspectParts(bvid, title, source) {
        sidePanel.returnFocus = source || null
        sidePanel.mode = "parts"
        sidePanel.open()
        panelBody.item.inspect(bvid, title)
    }

    // Keep controls below the caption, but let the browsing surfaces continue underneath it.
    Rectangle {
        visible: root.captionVisible && preferences.immersiveCaption && root.reveal < 1
        x: theme.sidebarWidth
        width: parent.width - x
        height: root.captionHeight
        color: theme.bgContent
    }

    RowLayout {
        anchors.fill: parent
        anchors.topMargin: root.captionHeight
        anchors.rightMargin: root.sidePanelDocked ? sidePanel.width + 10 : 0
        enabled: !root.immersive
        visible: root.reveal < 1
        spacing: 0

        Sidebar {
            updateAvailable: updatePreferences.availableFor === Qt.application.version
            controller: root.player
            page: root.page
            windowInset: root.titleInset
            width: theme.sidebarWidth
            Layout.preferredWidth: theme.sidebarWidth
            Layout.fillHeight: true
            onNavigate: destination => root.navigate(destination)
            onShowSavePlaylist: source => savePlaylistDialog.present(source)
            onShowSettings: source => settingsDialog.present(source)
            onShowPlugins: source => settingsDialog.presentSection(3, source)
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            color: theme.bgContent
            ColumnLayout {
                anchors.fill: parent
                // Only the browsing content reserves the playback dock's height.
                anchors.bottomMargin: theme.playerHeight
                spacing: 0

                TopBar {
                    id: topBar
                    onSearchTextChanged: if (searchText.trim().length === 0) searchPage.blankQuery = true
                    controller: root.player
                    canGoBack: root.pageIndex > 0
                    canGoForward: root.pageIndex + 1 < root.pageHistory.length
                    canRefresh: root.player.activeAccounts.length > 0 && (root.page === "home" || root.page === "live") && !root.player.discoveryBusy && !homePage.refreshing
                    onRefreshRequested: { root.player.refreshDiscovery(); homePage.refresh() }
                    Layout.fillWidth: true
                    Layout.preferredHeight: theme.topbarHeight
                    onBack: root.pageIndex -= 1
                    onForward: root.pageIndex += 1
                    onShowAccount: source => settingsDialog.presentSection(4, source)
                    onShowSettings: source => settingsDialog.presentSection(0, source)
                    onImportLink: source => importDialog.present(source)
                    onThemeSelected: themeId => preferences.themeId = themeId
                    onRequestCustomAccent: source => accentPicker.present(source)
                    onBrowseSearch: if (root.player.activeAccounts.length) root.navigate("search")
                    onSearch: text => root.submitSearch(text)
                }

                Item {
                    Layout.fillWidth: true
                    Layout.fillHeight: true

                    HomePage {
                        id: homePage
                        onOpenVideo: root.showImmersive(true)
                        visible: ["home","creators","live"].includes(root.page) || root.page.startsWith("source:")
                        section: root.page
                        onRequestAccount: source => settingsDialog.presentSection(4, source)
                        anchors.fill: parent
                        controller: root.player
                        motionEnabled: !preferences.reduceMotion
                        onShowParts: (bvid, title, source) => root.inspectParts(bvid, title, source)
                        onTrySearch: keyword => root.submitSearch(keyword)
                    }
                    MusicCatalog {
                        visible: root.page === "rank"
                        anchors.fill: parent
                        controller: root.player
                        section: "rank"
                    }
                    SearchPage {
                        id: searchPage
                        onScopeSelected: if (!blankQuery) root.player.searchVideos(topBar.searchText, scope)
                        visible: root.page === "search"
                        anchors.fill: parent
                        controller: root.player
                        blankQuery: true
                        recentSearches: searchPreferences.recentSearches
                        onHistoryUpdated: terms => searchPreferences.recentSearchesJson = JSON.stringify(terms)
                        onTrySearch: keyword => root.submitSearch(keyword)
                        onShowParts: (bvid, title, source) => root.inspectParts(bvid, title, source)
                    }
                    LibraryPage {
                        visible: root.page === "library"
                        anchors.fill: parent
                        controller: root.player
                        onShowSavePlaylist: source => savePlaylistDialog.present(source)
                    }
                    FavoritesPage {
                        recent: root.page === "recent"
                        visible: recent || root.page === "favorites"
                        anchors.fill: parent
                        controller: root.player
                    }
                }
            }
        }
    }

    PlayerBar {
        id: playerBar
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.leftMargin: browsingLeft * (1 - root.reveal)
        browsingLeft: theme.sidebarWidth
        height: theme.playerHeight + 12 * root.reveal
        z: 20
        controller: root.player
        stageBlend: root.reveal
        glassSource: immersivePage.glassSource
        coverInFlight: immersivePage.coverInFlight
        expanded: root.immersive
        queueOpen: sidePanel.visible && sidePanel.mode === "queue"
        commentsOpen: sidePanel.visible && sidePanel.mode === "comments"
        floatingLyricsOpen: root.floatingLyrics
        bubbleText: preferences.lyricsVisible && !root.immersive ? immersivePage.activeText : ""
        motionEnabled: !preferences.reduceMotion
        onOpenImmersive: root.showImmersive(!root.immersive)
        onToggleFloatingLyrics: root.floatingLyrics = !root.floatingLyrics
        onShowQueue: root.toggleSidePanel("queue")
        onShowComments: root.toggleSidePanel("comments")
        onShowCollection: root.inspectParts(root.player.currentBvid, root.player.title, playerBar)
        onShowSettings: settingsDialog.present()
    }

    ImmersivePage {
        id: immersivePage
        anchors.fill: parent
        anchors.topMargin: preferences.immersiveCaption ? 0 : root.captionHeight
        captionInset: preferences.immersiveCaption ? root.captionHeight : 0
        z: 10
        visible: root.immersive || root.reveal > 0
        enabled: root.immersive
        opacity: root.reveal
        controller: root.player
        reveal: root.reveal
        previewAvailable: root.immersive && root.visibility !== Window.Minimized
        footerHeight: playerBar.height
        panelInset: sidePanel.visible ? sidePanel.width + 20 : 0
        toolsRightInset: sidePanel.visible ? sidePanel.width + 36 : 28
        collectionOpen: sidePanel.visible && sidePanel.mode === "parts"
        windowInset: root.titleInset
        lyricsVisible: preferences.lyricsVisible
        lyricSizeOffset: (preferences.lyricSizeIndex - 1) * 3
        motionEnabled: !preferences.reduceMotion
        coverInFlight: root.reveal > 0 && root.reveal < 1
        onCollapse: root.showImmersive(false)
        onShowCollection: {
            if (collectionOpen) sidePanel.close()
            else root.inspectParts(root.player.currentBvid, root.player.title)
        }
        onShowLogin: loginDialog.openFor("bilibili")
    }

    FloatingLyricsWindow {
        visible: root.floatingLyrics && root.player.currentEntryId !== 0 && !immersivePage.platformVideo
        x: root.x + (root.width - width) / 2
        y: root.y + root.height - height - 96
        line: immersivePage.desktopText
        status: root.player.lyricRows.length ? "" : immersivePage.emptyStatus
        typography: immersivePage.lyricTypography
        subtitleLanguage: root.player.subtitleLanguage
        motionEnabled: !preferences.reduceMotion
        lyricSize: 24 + (preferences.lyricSizeIndex - 1) * 3
        onCloseRequested: root.floatingLyrics = false
    }

    Item {
        x: root.immersive ? 112 : 84
        width: root.immersive ? parent.width - x : theme.sidebarWidth - x
        height: root.titleInset
        visible: root.titleInset > 0
        z: 15
        DragHandler {
            target: null
            onActiveChanged: if (active) root.startSystemMove()
        }
    }
    // The window manager owns these actions; never simulate a move or resize by changing x/y/width/height.
    function toggleMaximized() {
        if (visibility === Window.Maximized) showNormal()
        else showMaximized()
    }

    component CaptionButton: ToolButton {
        id: action
        required property string glyph
        readonly property bool destructive: glyph === "close"
        width: 46
        height: 34
        padding: 0
        hoverEnabled: true
        Accessible.name: text
        background: Rectangle {
            color: action.destructive && (action.hovered || action.down) ? "#c42b1c"
                : action.down ? theme.bgPressed : action.hovered ? theme.bgHover : "transparent"
            border.width: action.visualFocus ? 1 : 0
            border.color: theme.accentDeep
        }
        contentItem: Item {
            id: captionGlyph
            readonly property color ink: action.destructive && (action.hovered || action.down)
                ? "#ffffff" : theme.text2
            Shape {
                anchors.centerIn: parent
                width: 12
                height: 12
                ShapePath {
                    strokeColor: captionGlyph.ink
                    strokeWidth: 1.2
                    fillColor: "transparent"
                    PathSvg { path: action.glyph === "minimize" ? "M 1 6 L 11 6"
                            : action.glyph === "restore" ? "M 3 3 L 3 1 L 11 1 L 11 9 L 9 9 M 1 3 L 9 3 L 9 11 L 1 11 Z"
                            : action.glyph === "maximize" ? "M 1 1 L 11 1 L 11 11 L 1 11 Z"
                            : "M 1 1 L 11 11 M 11 1 L 1 11" }
                }
            }
        }
    }

    Rectangle {
        id: caption
        objectName: "clientCaption"
        visible: root.captionVisible
        z: 40
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        height: root.captionHeight
        color: preferences.immersiveCaption ? "transparent" : theme.bgWindow

        Rectangle {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: 1
            visible: !preferences.immersiveCaption
            color: theme.divider
        }
        Item {
            anchors.left: parent.left
            anchors.right: captionActions.left
            height: parent.height
            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.LeftButton
                onDoubleClicked: root.toggleMaximized()
            }
            DragHandler {
                target: null
                acceptedButtons: Qt.LeftButton
                onActiveChanged: if (active) root.startSystemMove()
            }
            Row {
                anchors.left: parent.left
                anchors.leftMargin: 14
                anchors.verticalCenter: parent.verticalCenter
                spacing: 8
                opacity: preferences.immersiveCaption ? 0.8 : 1
                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: 15; height: 15; radius: 8
                    color: theme.accentSoft
                    Rectangle { anchors.centerIn: parent; width: 9; height: 9; radius: 5; color: theme.accent }
                }
                Label {
                    anchors.verticalCenter: parent.verticalCenter
                    text: root.title
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                    color: theme.text2
                }
            }
        }
        Row {
            id: captionActions
            anchors.right: parent.right
            height: parent.height
            CaptionButton { glyph: "minimize"; text: "最小化"; onClicked: root.showMinimized() }
            CaptionButton {
                glyph: root.visibility === Window.Maximized ? "restore" : "maximize"
                text: root.visibility === Window.Maximized ? "还原" : "最大化"
                onClicked: root.toggleMaximized()
            }
            CaptionButton { glyph: "close"; text: "关闭"; onClicked: root.close() }
        }
    }

    // Each strip excludes the corners so one hit region owns the operation.
    Repeater {
        model: root.captionVisible && root.visibility === Window.Windowed ? [
            [Qt.LeftEdge, Qt.SizeHorCursor], [Qt.RightEdge, Qt.SizeHorCursor],
            [Qt.TopEdge, Qt.SizeVerCursor], [Qt.BottomEdge, Qt.SizeVerCursor],
            [Qt.TopEdge | Qt.LeftEdge, Qt.SizeFDiagCursor], [Qt.BottomEdge | Qt.RightEdge, Qt.SizeFDiagCursor],
            [Qt.TopEdge | Qt.RightEdge, Qt.SizeBDiagCursor], [Qt.BottomEdge | Qt.LeftEdge, Qt.SizeBDiagCursor]
        ] : []
        delegate: MouseArea {
            required property var modelData
            readonly property int edges: modelData[0]
            readonly property bool leftEdge: (edges & Qt.LeftEdge) !== 0
            readonly property bool rightEdge: (edges & Qt.RightEdge) !== 0
            readonly property bool topEdge: (edges & Qt.TopEdge) !== 0
            readonly property bool bottomEdge: (edges & Qt.BottomEdge) !== 0
            readonly property bool horizontal: leftEdge || rightEdge
            readonly property bool vertical: topEdge || bottomEdge
            z: 41
            cursorShape: modelData[1]
            x: leftEdge ? 0 : rightEdge ? parent.width - width : root.resizeCorner
            y: topEdge ? 0 : bottomEdge ? parent.height - height : root.resizeCorner
            width: horizontal ? (vertical ? root.resizeCorner : root.resizeBorder) : parent.width - 2 * root.resizeCorner
            height: vertical ? (horizontal ? root.resizeCorner : root.resizeBorder) : parent.height - 2 * root.resizeCorner
            onPressed: root.startSystemResize(edges)
        }
    }

    Rectangle {
        id: flyingCover
        z: 30
        visible: immersivePage.coverInFlight
        readonly property rect from: playerBar.restingCoverRect
        readonly property rect to: immersivePage.transitionCoverRect
        x: from.x + (to.x - from.x) * root.reveal
        y: from.y + (to.y - from.y) * root.reveal
        width: from.width + (to.width - from.width) * root.reveal
        height: width
        radius: 8 + (width / 2 - 8) * root.reveal
        color: theme.bgInset
        Image {
            anchors.fill: parent
            source: root.player.cover
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            layer.enabled: true
            layer.effect: MultiEffect { maskEnabled: true; maskSource: flightMask }
        }
        Rectangle { id: flightMask; anchors.fill: parent; radius: flyingCover.radius; visible: false; layer.enabled: true }
    }

    Shortcut {
        sequence: "Esc"
        enabled: root.immersive && !sidePanel.visible && !settingsDialog.visible && !loginDialog.visible && !importDialog.visible && !playerBar.hasPopup
        onActivated: root.showImmersive(false)
    }

    Shortcut {
        sequence: StandardKey.Preferences
        enabled: !settingsDialog.visible && !importDialog.visible && !loginDialog.visible && !savePlaylistDialog.visible && !playerBar.hasPopup
        onActivated: settingsDialog.present()
    }

    Shortcut {
        sequence: "Ctrl+K"
        enabled: !settingsDialog.visible && !loginDialog.visible && !root.immersive
        onActivated: root.player.activeAccounts.length ? topBar.focusSearch() : settingsDialog.presentSection(4)
    }
    SettingsDialog {
        id: settingsDialog
        objectName: "settingsDialog"
        controller: root.player
        preferences: preferences
        updates: root.updates
        onRequestCustomAccent: source => accentPicker.present(source)
        onRequestAccount: provider => loginDialog.openFor(provider)
        onRequestWindowReset: {
            root.showNormal()
            root.width = 1280
            root.height = 840
        }
    }
    AccentColorDialog {
        id: accentPicker
        selectedColor: preferences.customAccent
        onColorApplied: accent => {
            preferences.customAccent = accent.toString()
            preferences.themeId = "custom"
        }
    }
    BiliLoginDialog { id: loginDialog; controller: root.player }

    Popup {
        id: sidePanel
        objectName: "sidePanel"
        property string mode: "queue"
        property Item returnFocus: null
        readonly property bool commentsMode: mode === "comments"
        readonly property bool partsMode: mode === "parts"
        parent: root.contentItem
        width: partsMode ? Math.min(390, root.width * 0.38) : commentsMode ? Math.min(414, root.width * 0.39) : 358
        x: parent.width - width - 10
        readonly property real bottomEdge: playerBar.y - 10
        height: root.sidePanelDocked ? bottomEdge - root.captionHeight - 10
            : root.immersive || commentsMode || partsMode ? bottomEdge - Math.max(root.titleInset, root.captionHeight) - 10
            : Math.min(584, bottomEdge - Math.max(root.titleInset, root.captionHeight) - 10)
        y: bottomEdge - height
        modal: false
        dim: false
        focus: true
        closePolicy: Popup.CloseOnEscape
        padding: 0
        background: Rectangle { color: Qt.alpha(theme.bgContent, theme.glassOpacity); border.color: theme.divider; radius: theme.radiusCard }
        onClosed: {
            if (partsMode && root.immersive) immersivePage.focusCollection()
            else if (partsMode && returnFocus && returnFocus.visible) returnFocus.forceActiveFocus()
            else if (commentsMode && root.immersive) playerBar.focusComments()
            else playerBar.focusQueue()
            returnFocus = null
        }
        contentItem: Item {
            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 18
                spacing: 12
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    Label {
                        text: sidePanel.partsMode ? "选集" : sidePanel.commentsMode ? "评论" : "播放队列"
                        font.pixelSize: 20
                        font.weight: Font.DemiBold
                        color: theme.text1
                    }
                    Label {
                        visible: sidePanel.commentsMode && panelBody.item && panelBody.item.topLevelTotal > 0
                        text: visible ? String(panelBody.item.topLevelTotal) : ""
                        color: theme.text2
                        leftPadding: 7
                        rightPadding: 7
                        topPadding: 2
                        bottomPadding: 2
                        font.pixelSize: 12
                        font.family: theme.numericFont
                        font.weight: Font.Medium
                        font.letterSpacing: 0.3
                        background: Rectangle { color: theme.bgInset; radius: height / 2 }
                    }
                    Item { Layout.fillWidth: true }
                    ToolButton {
                        implicitWidth: 34
                        implicitHeight: 34
                        padding: 0
                        Accessible.name: sidePanel.partsMode ? "关闭选集" : sidePanel.commentsMode ? "关闭视频评论" : "关闭播放队列"
                        contentItem: Item { LineIcon { anchors.centerIn: parent; name: "close"; color: theme.text2 } }
                        onClicked: sidePanel.close()
                    }
                }
                Rectangle { visible: sidePanel.commentsMode; Layout.fillWidth: true; Layout.preferredHeight: 1; color: theme.divider }
                Loader {
                    id: panelBody
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    sourceComponent: sidePanel.partsMode ? partsContent : sidePanel.commentsMode ? commentsContent : queueContent
                }
            }
        }
    }

    Component { id: queueContent; QueueView { controller: root.player } }
    Component {
        id: commentsContent
        CommentsView {
            controller: root.player
            panelOpen: sidePanel.visible
            onShowLogin: loginDialog.openFor("bilibili")
        }
    }

    Component {
        id: partsContent
        PartsView {
            controller: root.player
            onCloseRequested: sidePanel.close()
        }
    }

    ImportDialog {
        id: importDialog
        controller: root.player
        onAccepted: toast.show("已加入播放队列")
    }

    MuseaDialog {
        id: savePlaylistDialog
        title: "保存队列为歌单"
        symbol: "library"
        preferredWidth: 398
        primaryText: "保存歌单"
        secondaryText: "取消"
        primaryEnabled: playlistName.text.trim().length > 0 && !playlistName.inputMethodComposing
        focusTarget: playlistName
        onSubmitted: {
            if (!primaryEnabled) return
            root.player.saveCurrent(playlistName.text.trim())
            accept()
        }
        onClosed: playlistName.clear()
        contentItem: ColumnLayout {
            spacing: 10
            Label { text: "把当前队列保存到本地歌单。"; color: theme.text2 }
            MuseaField {
                id: playlistName
                Layout.fillWidth: true
                placeholderText: "歌单名（最多 40 字）"
                Accessible.name: "歌单名称"
                maximumLength: 40
                onAccepted: savePlaylistDialog.submitted()
            }
        }
    }

    Connections {
        target: root.player
        function onSourcesChanged() {
            if (root.page.startsWith("source:") && !root.player.activeAccounts.some(a => root.page === "source:" + a.id)
                || root.page === "rank" && !root.player.musicSources.length) {
                root.pageHistory = ["home"]
                root.pageIndex = 0
            }
            if (!root.player.activeAccounts.length) {
                root.pageHistory = ["home"]
                root.pageIndex = 0
                topBar.searchText = ""
                if (root.immersive) root.showImmersive(false)
                sidePanel.close()
            }
        }
        function onDisplayChanged() {
            if (!root.player.currentBvid && sidePanel.visible && sidePanel.commentsMode) sidePanel.close()
        }
        function onLyricsChanged() { preferences.aiEnabled = root.player.subtitlesEnabled }
        function onMessageChanged() {
            if (root.player.message && root.player.state !== "failed") toast.show(root.player.message)
        }
    }

    Popup {
        id: toast
        property string message: ""
        parent: root.contentItem
        x: (parent.width - width) / 2
        y: playerBar.y - height - 14
        width: Math.min(480, parent.width - 48, notice.implicitWidth + 32)
        padding: 11
        visible: false
        modal: false
        closePolicy: Popup.NoAutoClose
        Timer { id: toastTimer; interval: 2800; onTriggered: toast.close() }
        function show(text) {
            toast.message = text
            toast.open()
            toastTimer.restart()
        }
        contentItem: Label {
            id: notice
            text: toast.message
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            font.pixelSize: theme.caption
            color: "#FFFFFF"
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
        }
        background: Rectangle { color: Qt.alpha(theme.text1, 0.92); radius: 12 }
    }
}
