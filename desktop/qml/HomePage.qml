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

    // 长标题按语义折成均衡两行，避免 hero 窄栏出现孤字行
    function heroTitle(title) {
        const t = tidyTitle(title)
        if (t.length <= 8) return t
        let half = Math.ceil(t.length / 2)
        const space = t.lastIndexOf(" ", half)
        if (space > 0 && space >= half - 6) half = space
        const floor = Math.max(1, Math.ceil(t.length / 2) - 6)
        while (half > floor && /[A-Za-z0-9]/.test(t[half - 1]) && /[A-Za-z0-9]/.test(t[half])) half--
        return t.slice(0, half).trim() + "\n" + t.slice(half).trim()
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

    component Artwork: Item {
        id: tile
        property url source
        property int radius: theme.radiusCard
        property color base: theme.accentSoft
        property bool shadowed: true
        Rectangle { anchors.fill: parent; radius: tile.radius; color: tile.base }
        Image {
            anchors.fill: parent
            source: tile.source
            sourceSize.width: 500
            fillMode: Image.PreserveAspectCrop
            asynchronous: !String(source).startsWith("file:")
            layer.enabled: status === Image.Ready
            layer.effect: MultiEffect {
                maskEnabled: true
                maskSource: tileMask
                shadowEnabled: tile.shadowed
                shadowColor: Qt.rgba(0, 0, 0, theme.elevation1.alpha)
                shadowBlur: theme.elevation1.blur
                shadowVerticalOffset: theme.elevation1.offset
                shadowHorizontalOffset: 0
            }
        }
        Rectangle { id: tileMask; anchors.fill: parent; radius: tile.radius; visible: false; layer.enabled: true }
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
            LineIcon { anchors.centerIn: parent; width: 15; height: 15; name: "play"; color: theme.accentInk }
        }
        background: Rectangle {
            radius: height / 2
            color: badge.hovered ? theme.accentHover : theme.accent
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: Qt.alpha(theme.accent, 0.45)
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
                    font.pixelSize: sections.width < 560 ? 32 : 40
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
                    implicitHeight: coverSize + 44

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
                            readonly property bool ambient: ambientImage.status === Image.Ready
                            Rectangle {
                                width: parent.width
                                height: reel.coverSize
                                radius: theme.radiusCard
                                gradient: Gradient {
                                    orientation: Gradient.Horizontal
                                    GradientStop { position: 0; color: theme.heroLight }
                                    GradientStop { position: 0.43; color: theme.heroMid }
                                    GradientStop { position: 1; color: theme.heroDeep }
                                }
                                layer.enabled: true
                                layer.effect: MultiEffect {
                                    shadowEnabled: true
                                    shadowColor: Qt.rgba(0, 0, 0, theme.elevation2.alpha)
                                    shadowBlur: theme.elevation2.blur
                                    shadowVerticalOffset: theme.elevation2.offset
                                }
                            }
                            // 氛围底：封面放大模糊 + 暗遮罩，底色直接取自内容，换一首自动跟随；封面未就绪时回退薄荷渐变
                            Item {
                                id: heroAmbient
                                width: parent.width
                                height: reel.coverSize
                                opacity: heroContent.ambient ? 1 : 0
                                Behavior on opacity { enabled: home.motionEnabled; NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
                                Image {
                                    id: ambientImage
                                    anchors.fill: parent
                                    anchors.leftMargin: -parent.width * 0.25
                                    anchors.rightMargin: -parent.width * 0.25
                                    anchors.topMargin: -parent.height * 0.4
                                    anchors.bottomMargin: -parent.height * 0.4
                                    source: home.featured ? home.featured.cover : ""
                                    sourceSize.width: 500
                                    fillMode: Image.PreserveAspectCrop
                                    asynchronous: !String(source).startsWith("file:")
                                    layer.enabled: status === Image.Ready
                                    layer.effect: MultiEffect {
                                        blurEnabled: true
                                        blur: 0.9
                                        blurMax: 64
                                        saturation: 0.32
                                    }
                                }
                                Rectangle {
                                    anchors.fill: parent
                                    gradient: Gradient {
                                        orientation: Gradient.Horizontal
                                        GradientStop { position: 0; color: Qt.rgba(0.03, 0.05, 0.08, 0.80) }
                                        GradientStop { position: 0.52; color: Qt.rgba(0.03, 0.05, 0.08, 0.53) }
                                        GradientStop { position: 1; color: Qt.rgba(0.03, 0.05, 0.08, 0.14) }
                                    }
                                }
                                layer.enabled: true
                                layer.effect: MultiEffect {
                                    maskEnabled: true
                                    maskSource: heroMask
                                }
                            }
                            Rectangle {
                                id: heroMask
                                width: parent.width
                                height: reel.coverSize
                                radius: theme.radiusCard
                                visible: false
                                layer.enabled: true
                            }
                            Rectangle {
                                anchors.fill: heroAmbient
                                radius: theme.radiusCard
                                color: "transparent"
                                border.width: hero.visualFocus ? 2 : 0
                                border.color: heroContent.ambient ? Qt.rgba(1, 1, 1, 0.85) : theme.accentDeep
                                visible: hero.visualFocus
                            }
                            Artwork {
                                id: heroCover
                                anchors.right: parent.right
                                anchors.rightMargin: 12
                                y: (reel.coverSize - height) / 2
                                width: Math.min(parent.width * 0.46, reel.coverSize - 24)
                                height: width
                                source: home.featured ? home.featured.cover : ""
                                scale: home.motionEnabled && hero.hovered ? 1.025 : 1
                                Behavior on scale { enabled: home.motionEnabled; NumberAnimation { duration: 175; easing.type: Easing.OutCubic } }
                            }
                            Column {
                                anchors.left: parent.left
                                anchors.leftMargin: 16
                                y: (reel.coverSize - height) / 2
                                width: parent.width * 0.43
                                spacing: 5
                                Label { text: "主推"; color: heroContent.ambient ? Qt.rgba(1, 1, 1, 0.78) : theme.accentDeep; font.pixelSize: theme.caption; font.weight: Font.Medium }
                                Label {
                                    width: parent.width
                                    text: home.featured ? home.heroTitle(home.featured.title) : "音乐精选"
                                    textFormat: Text.PlainText
                                    wrapMode: Text.Wrap
                                    maximumLineCount: 2
                                    elide: Text.ElideRight
                                    lineHeight: 1.3
                                    lineHeightMode: Text.ProportionalHeight
                                    font.pixelSize: 18
                                    font.weight: Font.DemiBold
                                    color: heroContent.ambient ? "#ffffff" : theme.text1
                                    style: heroContent.ambient ? Text.Raised : Text.Normal
                                    styleColor: Qt.rgba(0, 0, 0, 0.35)
                                }
                                Label {
                                    text: "查看选集  ›"
                                    topPadding: 4
                                    bottomPadding: 4
                                    leftPadding: 12
                                    rightPadding: 12
                                    font.pixelSize: theme.caption
                                    color: heroContent.ambient ? "#ffffff" : theme.accentDeep
                                    background: Rectangle {
                                        radius: height / 2
                                        color: heroContent.ambient ? Qt.rgba(1, 1, 1, 0.16) : Qt.alpha(theme.bgContent, 0.75)
                                        border.width: heroContent.ambient ? 1 : 0
                                        border.color: Qt.rgba(1, 1, 1, 0.26)
                                    }
                                }
                            }
                            PlayBadge {
                                anchors.right: heroCover.right
                                anchors.rightMargin: 8
                                anchors.bottom: heroCover.bottom
                                anchors.bottomMargin: 10
                                reveal: home.featured && !home.controller.busy ? 1 : 0
                                onClicked: if (home.featured) home.controller.playResult(home.featured.bvid)
                            }
                            Label {
                                y: reel.coverSize + 5
                                width: parent.width
                                text: home.featured ? home.featured.author : ""
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                color: theme.text2
                                font.pixelSize: theme.caption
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
                                        Layout.preferredHeight: reel.coverSize + 44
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
                                                scale: feature.index === Math.round(track.contentX / reel.step) ? 1 : 0.86
                                                transformOrigin: Item.Center
                                                Behavior on scale { enabled: home.motionEnabled; NumberAnimation { duration: 320; easing.type: Easing.OutCubic } }
                                                Artwork {
                                                    anchors.fill: parent
                                                    radius: 12
                                                    source: feature.modelData.cover
                                                    transform: Translate {
                                                        y: home.motionEnabled && feature.hovered ? -2 : 0
                                                        Behavior on y { enabled: home.motionEnabled; NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
                                                    }
                                                }
                                                Rectangle {
                                                    anchors.fill: parent
                                                    radius: 12
                                                    color: "transparent"
                                                    border.color: Qt.rgba(1, 1, 1, 0.62)
                                                    opacity: feature.index === Math.round(track.contentX / reel.step) ? 1 : 0
                                                    Behavior on opacity { enabled: home.motionEnabled; NumberAnimation { duration: 320 } }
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
                                                x: Math.round(tileCover.width * (1 - tileCover.scale) / 2)
                                                y: tileCover.height - x + 5
                                                width: parent.width - 2 * x
                                                Label { width: parent.width; text: feature.modelData.title; textFormat: Text.PlainText; elide: Text.ElideRight; color: theme.text1; font.pixelSize: theme.body; renderType: Text.QtRendering }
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
                                visible: limit > 1
                                enabled: modelData < 0 ? reel.targetX > 0 : reel.targetX < limit
                                opacity: enabled ? 1 : 0.4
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
                                    Artwork { anchors.fill: parent; radius: theme.radiusCover; source: track.modelData.cover; shadowed: false }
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
                                    Label { Layout.fillWidth: true; text: track.modelData.author; textFormat: Text.PlainText; elide: Text.ElideRight; color: theme.text2; font.pixelSize: 12 }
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
