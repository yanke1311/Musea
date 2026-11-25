import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Effects
import QtCore as Core

ApplicationWindow {
    id: root
    required property QtObject player
    property QtObject updates: null
    visible: player.playbackRestored
    flags: Qt.platform.os === "osx" ? Qt.Window | Qt.ExpandedClientAreaHint | Qt.NoTitleBarBackgroundHint : Qt.Window
    title: "幕声 Musea"
    width: 1280
    height: 840
    minimumWidth: 1024
    minimumHeight: 680
    topPadding: Qt.platform.os === "osx" ? 0 : SafeArea.margins.top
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
    readonly property int titleInset: Qt.platform.os === "osx" ? Math.max(28, SafeArea.margins.top) : 0
    readonly property bool sidePanelDocked: sidePanel.visible && !immersive && width >= 1200
    property bool immersive: false
    property bool floatingLyrics: false
    property real reveal: 0
    Core.Settings {
        id: preferences
        location: Core.StandardPaths.writableLocation(Core.StandardPaths.AppConfigLocation).toString() + "/appearance.ini"
        property bool lyricsVisible: true
        property bool aiEnabled: false
        property bool reduceMotion: false
        property int lyricSizeIndex: 1
        property string themeId: "mint"
    }
    Binding { target: ThemePalette; property: "themeId"; value: preferences.themeId }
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
        player.refreshDiscovery()
    }

    function navigate(destination) {
        if (page === destination) return
        pageHistory = pageHistory.slice(0, pageIndex + 1).concat(destination)
        pageIndex += 1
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

    RowLayout {
        anchors.fill: parent
        anchors.bottomMargin: theme.playerHeight
        anchors.rightMargin: root.sidePanelDocked ? sidePanel.width + 10 : 0
        enabled: !root.immersive
        visible: root.reveal < 1
        spacing: 0

        Sidebar {
            controller: root.player
            page: root.page
            windowInset: root.titleInset
            width: theme.sidebarWidth
            Layout.preferredWidth: theme.sidebarWidth
            Layout.fillHeight: true
            onNavigate: destination => root.navigate(destination)
            onShowSavePlaylist: source => savePlaylistDialog.present(source)
            onShowSettings: source => settingsDialog.present(source)
            onShowAccount: source => loginDialog.present(source)
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            color: theme.bgContent
            gradient: root.page === "home" ? homeWash : null
            Gradient {
                id: homeWash
                GradientStop { position: 0; color: theme.heroLight }
                GradientStop { position: 0.55; color: theme.bgContent }
                GradientStop { position: 1; color: theme.bgContent }
            }
            Rectangle { anchors.left: parent.left; anchors.top: parent.top; anchors.bottom: parent.bottom; width: 1; color: theme.divider }
            ColumnLayout {
                anchors.fill: parent
                Layout.fillHeight: true
                spacing: 0

                TopBar {
                    id: topBar
                    controller: root.player
                    canGoBack: root.pageIndex > 0
                    canGoForward: root.pageIndex + 1 < root.pageHistory.length
                    canRefresh: root.page === "home" && !root.player.discoveryBusy
                    Layout.fillWidth: true
                    Layout.preferredHeight: theme.topbarHeight
                    onBack: root.pageIndex -= 1
                    onForward: root.pageIndex += 1
                    onImportLink: source => importDialog.present(source)
                    onThemeSelected: themeId => preferences.themeId = themeId
                    onSearch: {
                        root.navigate("search")
                        root.player.searchVideos(text)
                    }
                }

                Item {
                    Layout.fillWidth: true
                    Layout.fillHeight: true

                    HomePage {
                        visible: root.page === "home"
                        anchors.fill: parent
                        controller: root.player
                        motionEnabled: !preferences.reduceMotion
                        onShowParts: (bvid, title, source) => root.inspectParts(bvid, title, source)
                        onTrySearch: keyword => {
                            topBar.searchText = keyword
                            root.navigate("search")
                            root.player.searchVideos(keyword)
                        }
                    }
                    SearchPage {
                        visible: root.page === "search"
                        anchors.fill: parent
                        controller: root.player
                        onShowParts: (bvid, title, source) => root.inspectParts(bvid, title, source)
                    }
                    LibraryPage {
                        visible: root.page === "library"
                        anchors.fill: parent
                        controller: root.player
                        onShowSavePlaylist: source => savePlaylistDialog.present(source)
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
        anchors.leftMargin: theme.shellInset * (1 - root.reveal)
        anchors.rightMargin: anchors.leftMargin
        anchors.bottomMargin: anchors.leftMargin
        height: theme.playerHeight + 12 * root.reveal
        z: 20
        controller: root.player
        stageBlend: root.reveal
        coverInFlight: immersivePage.coverInFlight
        expanded: root.immersive
        queueOpen: sidePanel.visible && sidePanel.mode === "queue"
        commentsOpen: sidePanel.visible && sidePanel.mode === "comments"
        floatingLyricsOpen: root.floatingLyrics
        bubbleEnabled: preferences.lyricsVisible && !root.immersive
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
        onShowLogin: loginDialog.present()
    }

    FloatingLyricsWindow {
        visible: root.floatingLyrics && root.player.currentEntryId !== 0
        x: root.x + (root.width - width) / 2
        y: root.y + root.height - height - 96
        line: immersivePage.activeLine >= 0 ? root.player.lyricRows[immersivePage.activeLine]?.text || "" : root.player.lyricRows[0]?.text || ""
        status: root.player.lyricRows.length ? "" : root.player.lyricStatus || "在播放页开启 AI 读取 B 站字幕"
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

    SettingsDialog { id: settingsDialog; controller: root.player; preferences: preferences; updates: root.updates }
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
        height: root.sidePanelDocked ? bottomEdge - 10
            : root.immersive || commentsMode || partsMode ? bottomEdge - root.titleInset - 10
            : Math.min(584, bottomEdge - root.titleInset - 10)
        y: bottomEdge - height
        modal: false
        dim: false
        focus: true
        closePolicy: Popup.CloseOnEscape
        padding: 0
        background: Rectangle { color: theme.bgContent; border.color: theme.divider; radius: 14 }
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
            onShowLogin: loginDialog.present()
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
