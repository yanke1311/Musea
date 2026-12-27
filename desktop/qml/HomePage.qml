import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Effects

Item {
    id: home
    property string section: "home"
    signal requestAccount(Item source)
    readonly property bool connected: controller.biliActive === true || feed.sources.length > 0
    readonly property bool creatorsOnly: section === "creators"
    signal openVideo()
    signal showParts(string bvid, string title, Item source)
    required property QtObject controller
    property bool motionEnabled: true
    Theme { id: theme }
    readonly property var picks: controller.biliActive ? controller.discoveryRows : []
    readonly property bool music: feed.sources.length > 0
    readonly property bool liveOnly: section === "live" || section === "source:bilibili"
    readonly property bool showLive: (hasVideo || (controller.musicSources ?? []).length > 0) && (liveOnly || section === "home") && !feed.detail
    readonly property var tracks: (music || liveOnly ? [] : controller.relatedRows.length ? controller.relatedRows : picks)
        .filter(row => connected && !bundledIds.has(row.bvid) && !featuredBatch.some(card => card.bvid === row.bvid)).slice(0, 12)
    property int localHour: new Date().getHours()
    readonly property string greeting: localHour < 5 ? "夜深了" : localHour < 11 ? "早上好"
                                        : localHour < 14 ? "中午好" : localHour < 18 ? "下午好" : "晚上好"
    readonly property string accountName: controller.displayName ?? controller.accountName ?? ""
    property int dayNumber: calendarDay(new Date())
    readonly property bool hasVideo: controller.biliActive === true
    readonly property bool refreshing: live.loading
    function refresh() {
        if (!liveOnly && music) feed.refresh()
        if (showLive && !live.loading) live.next()
    }
    readonly property var bundledIds: live.bundled
    readonly property var featuredBatch: showLive ? live.displayRows : []
    LiveFeed {
        id: live
        objectName: "liveFeed"
        visible: home.showLive
        controller: home.controller
        daily: feed.daily
        full: home.liveOnly
        videoOnly: home.section === "source:bilibili"
        scope: [home.hasVideo,feed.activeKey,feed.selected,videoOnly].join("/")
        waitingForDaily: home.music && feed.pending("daily")
    }
    onSectionChanged: if (scroll.contentItem) scroll.contentItem.contentY = 0
    readonly property var featured: featuredBatch[0] || null
    function tidyTitle(title) {
        const cjk = "一-鿿　-〿！＂＇（）＊＋，－．／：；＜＝＞？＠［＼］＾＿｀｛｜｝～＂“”‘’《》〔〕【】\""
        return title.replace(new RegExp("([" + cjk + "]) +(?=[" + cjk + "])", "g"), "$1").trim()
    }

    function calendarDay(date) {
        return Math.floor(Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) / 86400000)
    }

    function syncFeaturedDate() {
        const now = new Date()
        localHour = now.getHours()
        const today = calendarDay(now)
        if (today !== dayNumber) {
            dayNumber = today
            live.next()
        }
    }

    onVisibleChanged: if (visible) syncFeaturedDate()
    Timer { interval: 60000; repeat: true; running: home.visible; onTriggered: home.syncFeaturedDate() }

    component Artwork: CoverArtwork {
        radius: theme.radiusCard
        decodeWidth: 500
    }

    component PlayBadge: Button {
        id: badge
        property real reveal: 0
        implicitWidth: 34
        implicitHeight: 34
        padding: 0
        opacity: reveal
        visible: opacity > 0
        scale: 0.8 + 0.2 * reveal
        Behavior on opacity { enabled: home.motionEnabled; NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
        Behavior on scale { enabled: home.motionEnabled; NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
        Accessible.name: "立即播放"
        contentItem: Item {
            LineIcon { anchors.centerIn: parent; width: Math.round(badge.width * 0.48); height: width; name: "play"; color: theme.accentInk }
        }
        background: Rectangle {
            radius: height / 2
            color: badge.hovered ? theme.accentHover : theme.accent
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: Qt.alpha(theme.text1, 0.22)
                shadowBlur: 0.35
                shadowVerticalOffset: 3
            }
        }
    }

    component EqBars: Item {
        id: eq
        implicitWidth: 14
        implicitHeight: 14
        Row {
            anchors.centerIn: parent
            spacing: 2
            Repeater {
                model: 3
                Rectangle {
                    required property int index
                    width: 3
                    radius: 1.5
                    color: theme.accentDeep
                    anchors.bottom: parent.bottom
                    height: 5
                    SequentialAnimation on height {
                        loops: Animation.Infinite
                        running: home.motionEnabled && eq.visible
                        NumberAnimation { from: 4; to: 13; duration: 340 + index * 90; easing.type: Easing.InOutQuad }
                        NumberAnimation { from: 13; to: 4; duration: 300 + index * 70; easing.type: Easing.InOutQuad }
                    }
                }
            }
        }
    }

    ColumnLayout {
        anchors.centerIn: parent
        visible: !home.connected
        spacing: 16
        LineIcon { Layout.alignment: Qt.AlignHCenter; width: 44; height: 44; name: "music"; color: theme.accentDeep }
        Label {
            Layout.alignment: Qt.AlignHCenter
            text: home.controller.loginState === "restoring" ? "正在恢复登录…" : "想听点什么？"
            font.pixelSize: 27; font.weight: Font.Bold; color: theme.text1
        }
        Label { Layout.alignment: Qt.AlignHCenter; text: "登录音乐平台，发现喜欢的音乐和现场。"; color: theme.text2 }
        MuseaButton {
            id: connectButton
            objectName: "connectSource"
            Layout.alignment: Qt.AlignHCenter
            text: "管理平台账号"
            emphasis: "primary"
            onClicked: home.requestAccount(connectButton)
        }
    }
    ScrollView {
        id: scroll
        visible: home.connected
        anchors.fill: parent
        contentWidth: availableWidth
        clip: true
        ColumnLayout {
            width: scroll.availableWidth
            spacing: 0
            ColumnLayout {
                id: sections
                Layout.fillWidth: true
                Layout.maximumWidth: 1160
                Layout.alignment: Qt.AlignHCenter
                Layout.margins: theme.compactDensity ? 22 : 32
                Layout.topMargin: 12
                spacing: theme.compactDensity ? 14 : 20
                Label {
                    visible: !home.music || home.liveOnly
                    objectName: "homeGreeting"
                    Layout.fillWidth: true
                    text: home.creatorsOnly ? "音乐 UP 主" : home.section === "live" ? "音乐现场" : home.section === "source:bilibili" ? "哔哩哔哩" : home.accountName ? home.greeting + "，" + home.accountName : home.greeting
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    font.pixelSize: sections.width < 560 ? 27 : 33
                    font.weight: Font.Bold
                    color: theme.text1
                }
                MusicCatalog {
                    id: feed
                    controller: home.controller
                    section: home.creatorsOnly || home.section.startsWith("source:") ? home.section : "home"
                    heading: home.creatorsOnly ? (home.hasVideo ? "艺人与 UP 主" : "艺人") :
                        home.section === "source:netease" ? "网易云音乐" : home.section === "source:qqmusic" ? "QQ 音乐" :
                        home.accountName ? home.greeting + "，" + home.accountName : home.greeting
                    visible: home.music && !home.liveOnly
                    Layout.fillWidth: true
                    Layout.minimumWidth: 1
                    onSearch: name => home.trySearch(name)
                    onDetailChanged: if (scroll.contentItem) scroll.contentItem.contentY = 0
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    visible: home.showLive
                    Label {
                        text: home.section === "live" ? "为你精选" : "音乐现场"
                        font.pixelSize: theme.title
                        font.weight: Font.Bold
                        color: theme.text1
                    }
                    Label {
                        visible: home.featuredBatch.length > 0
                        text: home.featuredBatch.length + " 条精选"
                        color: theme.accentDeep
                        font.pixelSize: 11
                        font.weight: Font.DemiBold
                        padding: 4
                        leftPadding: 9
                        rightPadding: 9
                        background: Rectangle { radius: height / 2; color: theme.accentSoft }
                    }
                    Item { Layout.fillWidth: true }
                    MuseaButton {
                        objectName: "nextFeatured"
                        text: live.loading ? "更新中…" : home.featured ? "换一批" : "重新获取"
                        enabled: !live.loading
                        onClicked: live.next()
                    }
                }
                Label {
                    Layout.fillWidth: true
                    visible: home.showLive && !live.loading && (!!live.notice || !home.featured)
                    text: live.notice || home.controller.discoveryError || "暂时没有可展示的现场"
                    color: theme.text2
                    wrapMode: Text.Wrap
                }
                GridLayout {
                    id: reel
                    objectName: "featuredReel"
                    visible: home.showLive && (live.loading || !!home.featured)
                    Layout.fillWidth: true
                    columns: width >= 675 ? 4 : 2
                    columnSpacing: 16
                    rowSpacing: 16
                    Repeater {
                        model: live.loading && !live.preview.length ? live.size : home.featuredBatch.length
                        delegate: ItemDelegate {
                            id: liveTile
                            required property int index
                            readonly property var modelData: home.featuredBatch[index] || ({})
                            readonly property bool waiting: !modelData.bvid && !modelData.key
                            readonly property bool video: live.isVideo(modelData)
                            function play() {
                                if (modelData.bvid) home.controller.playResult(modelData.bvid)
                                else {
                                    home.controller.playSongs([modelData])
                                    if (video) home.openVideo()
                                }
                            }
                            objectName: index === 0 ? "featuredHero" : "featuredTile"
                            Layout.preferredWidth: (reel.width - (reel.columns - 1) * 16) / reel.columns
                            Layout.fillWidth: true
                            Layout.preferredHeight: Math.floor(liveTile.Layout.preferredWidth * 9 / 16) + 51
                            padding: 0
                            enabled: !waiting && !home.controller.busy
                            Accessible.name: waiting ? "加载中" : (modelData.bvid ? "查看选集：" : video ? "播放现场视频：" : "播放现场音频：") + modelData.title
                            onClicked: modelData.bvid ? home.showParts(modelData.bvid, modelData.title, liveTile) : play()
                            background: SkeletonRows { visible: liveTile.waiting; kind: "card"; count: 1; imageHeight: Math.floor(liveTile.Layout.preferredWidth * 9 / 16) }
                            contentItem: ColumnLayout {
                                opacity: liveTile.waiting ? 0 : 1
                                Behavior on opacity {enabled:home.motionEnabled;NumberAnimation{duration:180}}
                                spacing: 6
                                Item {
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: Math.floor(liveTile.Layout.preferredWidth * 9 / 16)
                                    Artwork { anchors.fill: parent; source: liveTile.modelData.cover || ""; radius: theme.radiusCover }
                                    Label {
                                        anchors { top: parent.top; right: parent.right; margins: 7 }
                                        visible: text.length > 0
                                        text: liveTile.waiting ? "" : liveTile.video ? (liveTile.modelData.duration || "现场视频") : "现场音频"
                                        font.pixelSize: 11; color: "white"; padding: 4
                                        background: Rectangle { radius: 9; color: "#78000000" }
                                    }
                                    PlayBadge {
                                        anchors { bottom: parent.bottom; right: parent.right; margins: 9 }
                                        reveal: liveTile.hovered || liveTile.activeFocus ? 1 : 0
                                        onClicked: liveTile.play()
                                    }
                                }
                                Label {
                                    Layout.fillWidth: true
                                    text: home.tidyTitle(liveTile.modelData.title || " ")
                                    textFormat: Text.PlainText
                                    elide: Text.ElideRight
                                    font.weight: Font.DemiBold; font.pixelSize: theme.body
                                    color: liveTile.hovered ? theme.accentDeep : theme.text1
                                }
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 5
                                    SourceBadge { provider: liveTile.modelData.provider || "bilibili"; Layout.preferredWidth: 15; Layout.preferredHeight: 15 }
                                    Label {
                                        Layout.fillWidth: true
                                        elide: Text.ElideRight; textFormat: Text.PlainText
                                        text: liveTile.modelData.author || ""
                                        color: theme.text2; font.pixelSize: theme.caption
                                    }
                                }
                            }
                        }
                    }
                }
                ColumnLayout {
                    id: letterSlot
                    Layout.fillWidth: true
                }
                Label {
                    visible: home.showLive && home.tracks.length > 0
                    text: home.controller.relatedRows.length ? "相关推荐" : "更多音乐视频"
                    font.pixelSize: theme.title
                    font.weight: Font.DemiBold
                    color: theme.text1
                }
                GridLayout {
                    Layout.fillWidth: true
                    visible: home.showLive && home.tracks.length > 0
                    columns: width >= 680 ? 3 : 2
                    rowSpacing: 4
                    columnSpacing: 24
                    Repeater {
                        model: home.tracks
                        delegate: ItemDelegate {
                            id: track
                            required property var modelData
                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            Layout.preferredHeight: 68
                            padding: 5
                            enabled: !home.controller.busy
                            onClicked: home.showParts(modelData.bvid, modelData.title, track)
                            Accessible.name: "查看选集：" + modelData.title
                            background: Rectangle { radius: theme.radiusCard; color: track.hovered || track.activeFocus ? theme.bgHover : "transparent" }
                            contentItem: RowLayout {
                                spacing: 12
                                Item {
                                    Layout.preferredWidth: 56
                                    Layout.preferredHeight: 56
                                    Artwork { anchors.fill: parent; radius: theme.radiusCover; source: track.modelData.cover }
                                    PlayBadge {
                                        anchors.centerIn: parent
                                        implicitWidth: 28
                                        implicitHeight: 28
                                        reveal: track.hovered && !home.controller.busy ? 1 : 0
                                        onClicked: home.controller.playResult(track.modelData.bvid)
                                    }
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 3
                                    Label {
                                        Layout.fillWidth: true
                                        text: track.modelData.title
                                        textFormat: Text.PlainText
                                        elide: Text.ElideRight
                                        color: home.controller.currentBvid === track.modelData.bvid ? theme.accentDeep : theme.text1
                                        font.pixelSize: theme.body
                                        font.weight: home.controller.currentBvid === track.modelData.bvid ? Font.Medium : Font.Normal
                                    }
                                    Label { Layout.fillWidth: true; text: track.modelData.author; textFormat: Text.PlainText; elide: Text.ElideRight; color: theme.text2; font.pixelSize: theme.caption }
                                }
                                HeartButton {
                                    visible: track.hovered || track.activeFocus || marked
                                    marked: home.controller.isFavorite(track.modelData.bvid, "0", home.controller.favoriteIds, home.controller.firstPartIds)
                                    description: marked ? "取消喜欢这首歌" : "喜欢这首歌"
                                    onClicked: home.controller.toggleFavorite(track.modelData.bvid, "0", track.modelData.title, track.modelData.author, track.modelData.cover)
                                }
                                EqBars { visible: home.controller.currentBvid === track.modelData.bvid && home.controller.currentEntryId !== 0 }
                            }
                        }
                    }
                }
                HomeExtras {
                    objectName: "homeExtras"
                    Layout.fillWidth: true
                    controller: home.controller
                    letterSlot: letterSlot
                    artistsOnly: home.section !== "home" || !!feed.detail
                    showArtists: !home.music && !home.liveOnly
                    dayNumber: home.dayNumber
                    motionEnabled: home.motionEnabled
                    onSearch: keyword => home.trySearch(keyword)
                }
            }
        }
    }
    signal trySearch(string keyword)
}
