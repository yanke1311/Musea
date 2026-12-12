import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Effects

Item {
    id: home
    signal showParts(string bvid, string title, Item source)
    required property QtObject controller
    property bool motionEnabled: true
    Theme { id: theme }
    readonly property var picks: controller.discoveryRows
    readonly property var tracks: controller.relatedRows.length ? controller.relatedRows : picks.slice(5, 14)
    property int localHour: new Date().getHours()
    readonly property string greeting: localHour < 5 ? "夜深了" : localHour < 11 ? "早上好"
                                        : localHour < 14 ? "中午好" : localHour < 18 ? "下午好" : "晚上好"
    readonly property string accountName: controller.accountName ?? ""
    property int dayNumber: calendarDay(new Date())
    readonly property int batchSize: 6
    property var recentPicks: []
    property var heldBatch: null
    property int prefetchBudget: 2
    readonly property int sessionSeed: Math.floor(Math.random() * 2147483647)
    readonly property var featuredPool: {
        const rows = picks.slice()
        let seed = (sessionSeed ^ Math.imul(dayNumber, 1597334677)) >>> 0
        for (let i = rows.length - 1; i > 0; --i) {
            seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
            const swap = seed % (i + 1)
            const row = rows[i]
            rows[i] = rows[swap]
            rows[swap] = row
        }
        return rows
    }
    readonly property var bundledPicks: controller.bundledPicks ?? []
    readonly property var bundledIds: new Set(bundledPicks.map(row => row.bvid))
    readonly property var onlinePicks: featuredPool.filter(row => !bundledIds.has(row.bvid))
    readonly property var featuredBatch: heldBatch ?? assembleBatch([])
    readonly property int onlineReserve: onlinePicks.filter(row =>
        !recentPicks.some(previous => samePick(previous, row))
        && !featuredBatch.some(current => samePick(current, row))).length

    function samePick(left, right) {
        return left.bvid === right.bvid || left.title.trim().toLowerCase() === right.title.trim().toLowerCase()
    }

    function assembleBatch(current) {
        const batch = []
        const bundledOrder = featuredPool.filter(row => bundledIds.has(row.bvid)).concat(bundledPicks)
        const candidates = onlinePicks.concat(bundledOrder)
            .map((row, index) => ({ row, index, lastShown: recentPicks.findIndex(previous => samePick(previous, row)) }))
            .sort((left, right) => left.lastShown - right.lastShown || left.index - right.index)
        for (const { row } of candidates) {
            if (batch.length === batchSize) break
            if (!current.some(previous => samePick(previous, row)) && !batch.some(previous => samePick(previous, row)))
                batch.push(row)
        }
        // Only a very small catalogue can require sharing a card with the previous batch.
        for (const row of current) {
            if (batch.length === batchSize) break
            if (!batch.some(previous => samePick(previous, row)))
                batch.push(row)
        }
        return batch
    }

    function nextBatch() {
        const current = featuredBatch
        recentPicks = recentPicks.filter(row => !current.some(previous => samePick(previous, row))).concat(current).slice(-64)
        heldBatch = assembleBatch(current)
        prefetchBudget = Math.max(prefetchBudget, 2)
    }

    Timer {
        interval: 4000
        running: home.visible && home.onlineReserve < home.batchSize * 2
            && home.prefetchBudget > 0 && !home.controller.discoveryBusy
        onTriggered: {
            home.prefetchBudget--
            home.controller.refreshDiscovery()
        }
    }
    readonly property var featured: featuredBatch[0] || null
    readonly property var featuredTiles: {
        const candidates = featuredBatch.slice(1)
        const seen = new Set(featured ? [featured.author] : [])
        const varied = []
        const repeated = []
        for (const row of candidates) {
            if (seen.has(row.author)) repeated.push(row)
            else {
                seen.add(row.author)
                varied.push(row)
            }
        }
        return varied.concat(repeated)
    }

    // B 站标题常在汉字间插空格，展示时收紧以避免hero区孤行换行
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

    ScrollView {
        id: scroll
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
                    objectName: "homeGreeting"
                    Layout.fillWidth: true
                    text: home.accountName ? home.greeting + "，" + home.accountName + "。" : home.greeting + "。"
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    font.pixelSize: sections.width < 560 ? 27 : 33
                    font.weight: Font.Bold
                    color: theme.text1
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    Label {
                        text: home.localHour < 5 || home.localHour >= 18 ? "今晚的推荐" : "今天的推荐"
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
                        visible: home.featuredBatch.length > 0
                        text: "换一批"
                        onClicked: {
                            home.nextBatch()
                            reel.targetX = 0
                        }
                    }
                }
                Item {
                    id: reel
                    objectName: "featuredReel"
                    readonly property int heroWidth: Math.min(380, Math.floor(width * 0.39))
                    readonly property int coverSize: Math.max(1, Math.floor((width - heroWidth - 48) / 3))
                    readonly property int step: coverSize + spacing
                    readonly property int spacing: 16
                    Layout.fillWidth: true
                    implicitHeight: coverSize + Math.max(50, theme.body + theme.caption + 24)

                    ItemDelegate {
                        id: hero
                        objectName: "featuredHero"
                        width: reel.heroWidth
                        height: reel.implicitHeight
                        enabled: home.featured !== null && !home.controller.busy
                        padding: 0
                        Accessible.name: "主推 · 查看选集：" + (home.featured?.title || "")
                        onClicked: if (home.featured) home.showParts(home.featured.bvid, home.featured.title, hero)
                        background: Item {}
                        contentItem: Item {
                            id: heroContent
                            readonly property int inset: width < 300 ? 14 : 20
                            Rectangle {
                                anchors.fill: parent
                                color: theme.record
                                radius: theme.radiusCard
                                layer.enabled: true
                                layer.effect: MultiEffect {
                                    maskEnabled: true
                                    maskSource: heroMask
                                    autoPaddingEnabled: false
                                    maskThresholdMin: 0.5
                                    maskSpreadAtMin: 1
                                }
                                Image {
                                    anchors.fill: parent
                                    source: home.featured?.cover || ""
                                    sourceSize.width: 900
                                    asynchronous: !String(source).startsWith("file:")
                                    fillMode: Image.PreserveAspectCrop
                                    opacity: status === Image.Ready ? 1 : 0
                                    scale: home.motionEnabled && hero.hovered ? 1.035 : 1
                                    Behavior on scale { enabled: home.motionEnabled; NumberAnimation { duration: 380; easing.type: Easing.OutCubic } }
                                    Behavior on opacity { enabled: home.motionEnabled; NumberAnimation { duration: 220 } }
                                }
                                Rectangle {
                                    anchors.fill: parent
                                    gradient: Gradient {
                                        GradientStop { position: 0; color: "#48091013" }
                                        GradientStop { position: 0.36; color: "#54091013" }
                                        GradientStop { position: 0.72; color: "#ca090e12" }
                                        GradientStop { position: 1; color: "#ec090e12" }
                                    }
                                }
                            }
                            Rectangle {
                                id: heroMask
                                anchors.fill: parent
                                radius: theme.radiusCard
                                visible: false
                                layer.enabled: true
                            }
                            Rectangle {
                                anchors.fill: parent
                                radius: theme.radiusCard
                                color: "transparent"
                                border.width: hero.visualFocus ? 2 : 1
                                border.color: hero.visualFocus ? "white" : "#18000000"
                            }
                            Label {
                                anchors.left: parent.left
                                anchors.top: parent.top
                                anchors.margins: heroContent.inset
                                text: hero.hovered || hero.visualFocus ? "查看选集  ›" : "主推"
                                font.pixelSize: theme.caption
                                font.weight: Font.DemiBold
                                font.letterSpacing: 1
                                color: "white"
                                padding: 4
                                leftPadding: 10
                                rightPadding: 10
                                background: Rectangle { radius: height / 2; color: "#850c1214"; border.color: "#38ffffff" }
                            }
                            Column {
                                anchors.left: parent.left
                                anchors.bottom: parent.bottom
                                anchors.margins: heroContent.inset
                                width: heroPlay.x - x - 12
                                spacing: 5
                                Label {
                                    width: parent.width
                                    text: home.featured ? home.tidyTitle(home.featured.title) : "音乐精选"
                                    textFormat: Text.PlainText
                                    wrapMode: Text.Wrap
                                    maximumLineCount: 2
                                    elide: Text.ElideRight
                                    font.pixelSize: hero.width >= 340 ? 22 : 18
                                    font.weight: Font.Bold
                                    color: "white"
                                }
                                Label {
                                    width: parent.width
                                    text: home.featured?.author || ""
                                    textFormat: Text.PlainText
                                    elide: Text.ElideRight
                                    color: "#deffffff"
                                    font.pixelSize: theme.caption
                                }
                            }
                            PlayBadge {
                                id: heroPlay
                                anchors.right: parent.right
                                anchors.bottom: parent.bottom
                                anchors.margins: heroContent.inset
                                implicitWidth: hero.width >= 340 ? 44 : 38
                                implicitHeight: implicitWidth
                                reveal: home.featured && !home.controller.busy ? 1 : 0
                                onClicked: if (home.featured) home.controller.playResult(home.featured.bvid)
                            }
                        }
                    }
                    Item {
                        anchors.left: hero.right
                        anchors.leftMargin: reel.spacing
                        anchors.right: parent.right
                        height: parent.height

                        Flickable {
                            id: track
                            anchors.fill: parent
                            clip: true
                            interactive: false
                            pixelAligned: true
                            contentX: reel.targetX
                            contentWidth: featuredRow.width
                            contentHeight: height
                            Behavior on contentX {
                                enabled: home.motionEnabled
                                NumberAnimation { duration: 320; easing.type: Easing.OutCubic }
                            }
                            RowLayout {
                                id: featuredRow
                                spacing: 16
                                Repeater {
                                    model: home.featuredTiles
                                    delegate: ItemDelegate {
                                        id: feature
                                        required property var modelData
                                        required property int index
                                        objectName: "featuredTile"
                                        Layout.preferredWidth: reel.coverSize
                                        Layout.preferredHeight: reel.implicitHeight
                                        Layout.alignment: Qt.AlignTop
                                        padding: 0
                                        enabled: !home.controller.busy
                                        onClicked: home.showParts(modelData.bvid, modelData.title, feature)
                                        Accessible.name: "查看选集：" + modelData.title
                                        background: Rectangle {
                                            radius: theme.radiusCard
                                            color: "transparent"
                                            border.width: feature.visualFocus ? 1 : 0
                                            border.color: theme.accentDeep
                                        }
                                        contentItem: Item {
                                            Item {
                                                id: tileCover
                                                width: parent.width
                                                height: width
                                                Artwork {
                                                    anchors.fill: parent
                                                    radius: 12
                                                    source: feature.modelData.cover
                                                    transform: Translate {
                                                        y: home.motionEnabled && feature.hovered ? -2 : 0
                                                        Behavior on y { enabled: home.motionEnabled; NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
                                                    }
                                                }
                                                PlayBadge {
                                                    anchors.right: parent.right
                                                    anchors.rightMargin: 8
                                                    anchors.bottom: parent.bottom
                                                    anchors.bottomMargin: 8
                                                    reveal: (feature.hovered || feature.activeFocus || activeFocus) && !home.controller.busy ? 1 : 0
                                                    onClicked: home.controller.playResult(feature.modelData.bvid)
                                                }
                                            }
                                            Column {
                                                spacing: 4
                                                y: tileCover.height + 7
                                                width: parent.width
                                                Label { width: parent.width; text: feature.modelData.title; textFormat: Text.PlainText; elide: Text.ElideRight; color: theme.text1; font.pixelSize: theme.body; font.weight: Font.Medium; renderType: Text.QtRendering }
                                                Label { width: parent.width; text: feature.modelData.author; textFormat: Text.PlainText; elide: Text.ElideRight; color: theme.text2; font.pixelSize: theme.caption; renderType: Text.QtRendering }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        Repeater {
                            model: [-1, 1]
                            delegate: ToolButton {
                                id: arrow
                                required property int modelData
                                readonly property int limit: Math.max(0, track.contentWidth - track.width)
                                anchors.verticalCenter: parent.top
                                anchors.verticalCenterOffset: reel.coverSize / 2
                                x: modelData < 0 ? 7 : parent.width - width - 7
                                width: 34
                                height: 34
                                padding: 0
                                text: modelData < 0 ? "上一张推荐" : "下一张推荐"
                                visible: limit > 1 && enabled
                                enabled: modelData < 0 ? reel.targetX > 0 : reel.targetX < limit
                                onClicked: reel.targetX = Math.max(0, Math.min(limit, reel.targetX + modelData * reel.step))
                                contentItem: Item {
                                    LineIcon {
                                        anchors.centerIn: parent
                                        name: arrow.modelData < 0 ? "back" : "forward"
                                        color: "#193129"
                                        width: 16
                                        height: 16
                                    }
                                }
                                background: Rectangle {
                                    radius: width / 2
                                    color: "#ccffffff"
                                    border.color: "#e6ffffff"
                                    Rectangle {
                                        id: arrowMask
                                        anchors.fill: parent
                                        radius: width / 2
                                        visible: false
                                        layer.enabled: true
                                    }
                                    ShaderEffectSource {
                                        anchors.fill: parent
                                        sourceItem: track
                                        sourceRect: Qt.rect(arrow.x, arrow.y, width, height)
                                        visible: false
                                        id: arrowSample
                                    }
                                    MultiEffect {
                                        anchors.fill: parent
                                        source: arrowSample
                                        maskEnabled: true
                                        maskSource: arrowMask
                                        blurEnabled: true
                                        blurMax: 16
                                        blur: 0.85
                                        opacity: arrow.hovered ? 0.15 : 0.28
                                        autoPaddingEnabled: false
                                    }
                                }
                            }
                        }
                    }

                    property real targetX: 0
                    onWidthChanged: targetX = 0
                    Connections {
                        target: home
                        function onFeaturedBatchChanged() { reel.targetX = 0 }
                    }
                }
                ColumnLayout {
                    id: letterSlot
                    Layout.fillWidth: true
                }
                Label {
                    visible: home.tracks.length > 0
                    text: home.controller.relatedRows.length ? "相关推荐" : "更多音乐视频"
                    font.pixelSize: theme.title
                    font.weight: Font.DemiBold
                    color: theme.text1
                }
                GridLayout {
                    Layout.fillWidth: true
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
                    dayNumber: home.dayNumber
                    motionEnabled: home.motionEnabled
                    onSearch: keyword => home.trySearch(keyword)
                }
            }
        }
    }
    signal trySearch(string keyword)
}
