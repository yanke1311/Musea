import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Layouts
import QtMultimedia

Item {
    id: bar
    Theme { id: theme }
    required property QtObject controller
    property alias coverAnchor: coverTile
    property bool expanded: false
    property bool coverInFlight: false
    property real stageBlend: 0
    property bool floatingLyricsOpen: false
    property bool commentsOpen: false
    property bool motionEnabled: true
    property bool queueOpen: false
    property bool bubbleEnabled: false
    readonly property bool hasPopup: volumePopup.visible || orderMenu.visible || moreMenu.visible
    readonly property bool playing: controller.media && controller.media.playbackState === MediaPlayer.PlayingState
    readonly property color controlInk: theme.text1
    readonly property color controlMuted: theme.text2
    readonly property int sideWidth: Math.min(expanded ? 280 : 320, Math.floor(width * 0.25))
    readonly property real inset: 20 + 8 * stageBlend
    readonly property int restingCoverSize: 56
    readonly property rect restingCoverRect: Qt.rect(x + theme.shellInset * stageBlend + 20,
        y + height - theme.shellInset * stageBlend - (theme.playerHeight + restingCoverSize) / 2,
        restingCoverSize, restingCoverSize)
    readonly property string bubbleText: {
        if (!bubbleEnabled || expanded || controller.currentEntryId === 0 || !controller.media) return ""
        const rows = controller.lyricRows
        if (!rows.length) return ""
        const ms = controller.media.position
        let lo = 0, hi = rows.length
        while (lo < hi) {
            const mid = (lo + hi) >> 1
            if (rows[mid].ms <= ms) lo = mid + 1
            else hi = mid
        }
        const line = rows[lo - 1]
        return line && (line.endMs === undefined || ms < line.endMs) ? line.text : ""
    }
    signal openImmersive()
    signal toggleFloatingLyrics()
    signal showComments()
    signal showCollection()
    signal showQueue()
    signal showSettings()

    function focusQueue() { queueButton.forceActiveFocus() }
    function focusComments() { commentsButton.forceActiveFocus() }

    component TransportButton: ToolButton {
        id: action
        required property string symbol
        required property string description
        property bool emphasized: false
        implicitWidth: 36
        implicitHeight: 36
        padding: 0
        Accessible.name: description
        ToolTip.visible: hovered
        ToolTip.text: description
        contentItem: Item {
            LineIcon {
                anchors.centerIn: parent
                width: 22
                height: 22
                name: action.symbol
                color: action.emphasized ? theme.accentDeep : bar.controlInk
                opacity: action.enabled ? 1 : 0.4
                scale: !bar.motionEnabled || !action.enabled ? 1 : action.down ? 0.9 : action.hovered ? 1.08 : 1
                Behavior on scale {
                    enabled: bar.motionEnabled
                    NumberAnimation { duration: 145; easing.type: Easing.OutBack }
                }
            }
        }
        background: Rectangle {
            radius: height / 2
            color: action.down ? theme.bgPressed : action.emphasized ? theme.accentSoft : action.hovered ? theme.bgHover : "transparent"
            border.width: action.visualFocus ? 1 : 0
            border.color: theme.accentDeep
        }
    }

    Rectangle {
        anchors.fill: parent
        radius: theme.radiusCard * (1 - bar.stageBlend)
        opacity: 1 - bar.stageBlend
        color: theme.bgContent
        layer.enabled: bar.stageBlend < 0.5
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: Qt.rgba(0, 0, 0, 0.10)
            shadowBlur: 0.35
            shadowVerticalOffset: -3
            shadowHorizontalOffset: 0
        }
        Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top; height: 1; color: theme.divider }
    }

    // 歌词气泡：悬浮于进度条上方，点击进入沉浸页
    Button {
        id: lyricBubble
        anchors.horizontalCenter: center.horizontalCenter
        anchors.bottom: parent.top
        anchors.bottomMargin: 10
        visible: opacity > 0
        opacity: bar.bubbleText.length > 0 ? 1 : 0
        Behavior on opacity { enabled: bar.motionEnabled; NumberAnimation { duration: 180; easing.type: Easing.InOutQuad } }
        padding: 0
        leftPadding: 16
        rightPadding: 16
        topPadding: 8
        bottomPadding: 8
        Accessible.name: "当前歌词，点击展开沉浸播放"
        onClicked: bar.openImmersive()
        contentItem: RowLayout {
            spacing: 6
            Label { text: "词"; color: bar.controlMuted; font.pixelSize: theme.caption }
            Label {
                text: bar.bubbleText
                textFormat: Text.PlainText
                color: bar.controlInk
                font.pixelSize: theme.body
                elide: Text.ElideRight
                Layout.maximumWidth: 420
            }
        }
        background: Item {
            Rectangle {
                anchors.fill: parent
                radius: 12
                color: theme.bgContent
                layer.enabled: true
                layer.effect: MultiEffect {
                    shadowEnabled: true
                    shadowColor: Qt.rgba(0, 0, 0, 0.16)
                    shadowBlur: 0.4
                    shadowVerticalOffset: 4
                }
            }
            Canvas {
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.top: parent.bottom
                anchors.topMargin: -1
                width: 14
                height: 7
                onPaint: {
                    const ctx = getContext("2d")
                    ctx.fillStyle = theme.bgContent
                    ctx.beginPath()
                    ctx.moveTo(0, 0)
                    ctx.lineTo(width, 0)
                    ctx.lineTo(width / 2, height)
                    ctx.closePath()
                    ctx.fill()
                }
            }
        }
    }

    RowLayout {
        anchors.left: parent.left
        anchors.leftMargin: bar.inset
        anchors.verticalCenter: parent.verticalCenter
        width: bar.sideWidth
        spacing: 12

        Button {
            id: coverTile
            Layout.preferredWidth: bar.restingCoverSize - 12 * bar.stageBlend
            Layout.preferredHeight: Layout.preferredWidth
            padding: 0
            opacity: bar.coverInFlight ? 0 : 1
            enabled: bar.controller.currentEntryId !== 0
            Accessible.name: bar.expanded ? "收起沉浸播放" : "展开沉浸播放"
            onClicked: bar.openImmersive()
            background: Rectangle { radius: theme.radiusCover; color: theme.bgInset }
            contentItem: Item {
                Image {
                    anchors.fill: parent
                    source: bar.controller.coverThumbnail
                    sourceSize.width: 112
                    asynchronous: !String(source).startsWith("file:")
                    fillMode: Image.PreserveAspectCrop
                    layer.enabled: status === Image.Ready
                    layer.effect: MultiEffect { maskEnabled: true; maskSource: coverMask }
                }
                Rectangle {
                    id: coverMask
                    anchors.fill: parent
                    radius: theme.radiusCover
                    visible: false
                    layer.enabled: true
                }
                Rectangle {
                    anchors.fill: parent
                    radius: theme.radiusCover
                    color: Qt.alpha(theme.text1, 0.4)
                    visible: coverTile.enabled && (coverTile.hovered || coverTile.visualFocus)
                    border.width: coverTile.visualFocus ? 2 : 0
                    border.color: "white"
                    LineIcon {
                        anchors.centerIn: parent
                        width: 19
                        height: 19
                        name: bar.expanded ? "down" : "expand"
                        color: "white"
                    }
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2
            RowLayout {
                Layout.fillWidth: true
                spacing: 6
                Label {
                    Layout.fillWidth: true
                    text: bar.expanded && bar.controller.title.includes(" · ")
                        ? bar.controller.title.split(" · ").pop() : bar.controller.title || "未在播放"
                    font.pixelSize: theme.body
                    font.weight: Font.Medium
                    color: bar.controller.title ? bar.controlInk : theme.text2
                    elide: Text.ElideRight
                    textFormat: Text.PlainText
                }
                Label {
                    visible: !bar.expanded && text.length > 0
                    text: bar.controller.artist || ""
                    Layout.maximumWidth: 120
                    font.pixelSize: theme.caption
                    color: bar.controlMuted
                    elide: Text.ElideRight
                    textFormat: Text.PlainText
                }
            }
            RowLayout {
                spacing: 0
                TransportButton {
                    id: commentsButton
                    implicitWidth: 28
                    implicitHeight: 28
                    symbol: "comment"
                    description: bar.commentsOpen ? "收起视频评论" : "查看视频评论"
                    emphasized: bar.commentsOpen
                    enabled: bar.controller.currentBvid.length > 0
                    onClicked: bar.showComments()
                }
                TransportButton {
                    id: moreButton
                    implicitWidth: 28
                    implicitHeight: 28
                    symbol: "more"
                    description: "更多操作"
                    enabled: bar.controller.currentBvid.length > 0
                    onClicked: moreMenu.open()
                    MuseaMenu {
                        id: moreMenu
                        y: -height - 8
                        width: 168
                        onClosed: moreButton.forceActiveFocus()
                        MuseaMenuItem {
                            text: "加入播放队列"
                            onTriggered: bar.controller.enqueueVideo(bar.controller.currentBvid)
                        }
                        MuseaMenuItem {
                            text: "查看选集"
                            onTriggered: bar.showCollection()
                        }
                        MuseaMenuItem {
                            text: "复制 BV 号"
                            onTriggered: Qt.application.clipboard.setText(bar.controller.currentBvid)
                        }
                    }
                }
                Item { Layout.fillWidth: true }
            }
            Label {
                Layout.fillWidth: true
                visible: bar.controller.state === "failed" && bar.controller.message.length > 0
                text: bar.controller.message
                font.pixelSize: theme.caption
                color: theme.danger
                elide: Text.ElideRight
                textFormat: Text.PlainText
            }
        }
    }

    ColumnLayout {
        id: center
        anchors.centerIn: parent
        width: Math.min(bar.expanded ? 620 : 640, bar.width - 2 * (bar.sideWidth + bar.inset + 20))
        spacing: 5

        Item {
            Layout.fillWidth: true
            Layout.preferredHeight: playToggle.implicitHeight

            Row {
                id: transport
                anchors.centerIn: parent
                spacing: bar.expanded ? 18 : 16
                TransportButton {
                    anchors.verticalCenter: parent.verticalCenter
                    symbol: "previous"
                    description: "上一首"
                    enabled: bar.controller.hasPrevious && !bar.controller.busy
                    onClicked: bar.controller.previous()
                }
                Button {
                    id: playToggle
                    objectName: "playToggle"
                    implicitWidth: bar.expanded ? 40 : 44
                    implicitHeight: implicitWidth
                    padding: 0
                    enabled: bar.controller.currentEntryId !== 0 && !bar.controller.busy
                    Accessible.name: bar.playing ? "暂停" : "播放"
                    onClicked: bar.controller.togglePlay()
                    scale: !bar.motionEnabled || !enabled ? 1 : down ? 0.93 : hovered ? 1.045 : 1
                    Behavior on scale {
                        enabled: bar.motionEnabled
                        NumberAnimation { duration: 170; easing.type: Easing.OutBack }
                    }
                    contentItem: Item {
                        LineIcon {
                            objectName: "playGlyph"
                            anchors.centerIn: parent
                            width: Math.round(playToggle.implicitWidth * 0.3) * 2
                            height: width
                            name: bar.playing ? "pause" : "play"
                            color: playToggle.enabled ? theme.accentInk : theme.text3
                        }
                    }
                    background: Rectangle {
                        radius: height / 2
                        color: !playToggle.enabled ? theme.bgInset : playToggle.hovered ? theme.accentHover : theme.accent
                        border.width: playToggle.visualFocus ? 2 : 0
                        border.color: bar.controlInk
                    }
                }
                TransportButton {
                    anchors.verticalCenter: parent.verticalCenter
                    symbol: "next"
                    description: "下一首"
                    enabled: bar.controller.hasNext && !bar.controller.busy
                    onClicked: bar.controller.next()
                }
            }

            TransportButton {
                id: orderButton
                anchors.right: transport.left
                anchors.rightMargin: 12
                anchors.verticalCenter: transport.verticalCenter
                symbol: theme.playOrderIcons[bar.controller.playOrder]
                description: "播放顺序：" + theme.playOrderNames[bar.controller.playOrder]
                emphasized: bar.controller.playOrder !== 0
                enabled: bar.controller.canSetPlayOrder
                onClicked: orderMenu.open()

                MuseaMenu {
                    id: orderMenu
                    y: -height - 8
                    width: 156
                    onClosed: orderButton.forceActiveFocus()
                    Instantiator {
                        model: theme.playOrderNames
                        delegate: MuseaMenuItem {
                            required property int index
                            required property string modelData
                            text: modelData
                            checkable: true
                            autoExclusive: true
                            checked: index === bar.controller.playOrder
                            onTriggered: bar.controller.setPlayOrder(index)
                        }
                        onObjectAdded: (index, object) => orderMenu.insertItem(index, object)
                        onObjectRemoved: (index, object) => orderMenu.removeItem(object)
                    }
                }
            }

            TransportButton {
                id: volumeButton
                anchors.left: transport.right
                anchors.leftMargin: 12
                anchors.verticalCenter: transport.verticalCenter
                symbol: bar.controller.volume > 0 ? "volume" : "mute"
                description: "音量"
                onClicked: volumePopup.open()
                Popup {
                    id: volumePopup
                    width: 58
                    height: 148
                    x: (parent.width - width) / 2
                    y: -height - 8
                    focus: true
                    background: Rectangle { radius: 12; color: theme.bgContent; border.color: theme.divider }
                    onOpened: volume.forceActiveFocus()
                    onClosed: volumeButton.forceActiveFocus()
                    contentItem: ColumnLayout {
                        spacing: 5
                        Label {
                            Layout.alignment: Qt.AlignHCenter
                            text: Math.round(bar.controller.volume * 100) + "%"
                            color: theme.text2
                            font.pixelSize: theme.caption
                        }
                        Slider {
                            id: volume
                            Layout.fillHeight: true
                            Layout.alignment: Qt.AlignHCenter
                            orientation: Qt.Vertical
                            from: 0
                            to: 1
                            stepSize: 0.01
                            value: bar.controller.volume
                            palette.dark: theme.accent
                            palette.midlight: theme.bgInset
                            Accessible.name: "播放音量"
                            onMoved: bar.controller.setVolume(value)
                        }
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Label {
                Layout.preferredWidth: 44
                horizontalAlignment: Text.AlignRight
                text: theme.formatTime(seek.pressed ? seek.value : (bar.controller.media ? bar.controller.media.position : 0))
                font.pixelSize: 11
                font.family: theme.numericFont
                font.weight: Font.Medium
                font.letterSpacing: 0.3
                color: bar.controlMuted
            }
            Slider {
                id: seek
                objectName: "seekSlider"
                Layout.fillWidth: true
                Layout.preferredHeight: 18
                padding: 0
                from: 0
                to: Math.max(1, bar.controller.media ? bar.controller.media.duration : 1)
                enabled: bar.controller.media && bar.controller.media.seekable
                Accessible.name: "播放进度"
                property real requestedPosition: 0
                background: Rectangle {
                    y: (seek.height - height) / 2
                    width: seek.availableWidth
                    height: seek.hovered || seek.pressed ? 6 : 4
                    radius: 2
                    color: bar.expanded ? Qt.alpha(theme.text1, 0.17) : theme.bgInset
                    Rectangle { height: parent.height; width: parent.width * seek.visualPosition; radius: 2; color: theme.accent }
                }
                handle: Rectangle {
                    x: seek.visualPosition * (seek.availableWidth - width)
                    y: (seek.height - height) / 2
                    width: 12
                    height: 12
                    radius: width / 2
                    color: seek.enabled ? theme.accent : theme.text3
                    border.width: seek.visualFocus ? 2 : 0
                    border.color: bar.controlInk
                }
                Binding on value {
                    when: !seek.pressed
                    value: bar.controller.media ? bar.controller.media.position : 0
                    restoreMode: Binding.RestoreNone
                }
                onMoved: {
                    requestedPosition = value
                    if (!pressed) bar.controller.seek(Math.round(value))
                }
                onPressedChanged: {
                    if (pressed) requestedPosition = value
                    else if (enabled) bar.controller.seek(Math.round(requestedPosition))
                }
            }
            Label {
                Layout.preferredWidth: 44
                text: theme.formatTime(bar.controller.media ? bar.controller.media.duration : 0)
                font.pixelSize: 11
                font.family: theme.numericFont
                font.weight: Font.Medium
                font.letterSpacing: 0.3
                color: bar.controlMuted
            }
        }
    }

    Row {
        anchors.right: parent.right
        anchors.rightMargin: bar.inset
        anchors.verticalCenter: parent.verticalCenter
        spacing: 10
        component DockButton: Button {
            id: dock
            property bool marked: false
            width: 34
            height: 32
            ToolTip.visible: hovered
            ToolTip.text: Accessible.name
            contentItem: Label {
                text: dock.text
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
                font.weight: Font.DemiBold
                color: dock.marked ? theme.accentDeep : bar.controlMuted
            }
            background: Rectangle {
                radius: 6
                color: dock.marked ? theme.accentSoft : dock.hovered ? theme.bgHover : "transparent"
                border.width: dock.visualFocus ? 2 : 1
                border.color: dock.marked || dock.visualFocus ? theme.accentDeep : theme.divider
            }
        }
        DockButton {
            text: "词"
            marked: bar.floatingLyricsOpen
            enabled: bar.controller.currentEntryId !== 0
            Accessible.name: bar.floatingLyricsOpen ? "关闭桌面歌词" : "开启桌面歌词"
            onClicked: bar.toggleFloatingLyrics()
        }
        DockButton {
            visible: bar.expanded && bar.controller.currentBvid.length > 0
            text: bar.controller.subtitlesBusy ? "…" : "AI"
            marked: bar.controller.subtitlesEnabled
            Accessible.name: bar.controller.subtitlesEnabled ? "关闭 AI / B 站字幕" : "开启 AI / B 站字幕"
            ToolTip.text: bar.controller.lyricStatus || Accessible.name
            onClicked: bar.controller.toggleSubtitles()
        }
        TransportButton {
            id: queueButton
            symbol: "queue"
            description: bar.queueOpen ? "收起播放队列" : "播放队列"
            emphasized: bar.queueOpen
            onClicked: bar.showQueue()
        }
        TransportButton { visible: bar.expanded; symbol: "settings"; description: "设置"; onClicked: bar.showSettings() }
    }

}
