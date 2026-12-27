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
    property Item glassSource: null
    property bool floatingLyricsOpen: false
    property bool commentsOpen: false
    property bool motionEnabled: true
    property bool queueOpen: false
    property string bubbleText: ""
    readonly property bool hasPopup: volumePopup.visible || orderMenu.visible || moreMenu.visible
    // 按钮图标跟随播放意图：出错待处理与恢复加载期间，播放器的真实状态可能与用户的意图不一致。
    readonly property bool playing: controller.playIntent
    readonly property color controlInk: theme.text1
    readonly property color controlMuted: theme.text2
    property real browsingLeft: 0
    readonly property int capsuleInset: 16
    readonly property int restingCapsuleHeight: 64
    readonly property int restingBottomInset: 9
    readonly property int coverInset: 9
    readonly property int restingCoverSize: 46
    // The flight starts at the browsing endpoint even while the dock is morphing.
    readonly property rect restingCoverRect: Qt.rect(
        browsingLeft + capsuleInset + coverInset,
        y + height - restingBottomInset - (restingCapsuleHeight + restingCoverSize) / 2,
        restingCoverSize, restingCoverSize)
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
        implicitWidth: 32
        implicitHeight: 32
        padding: 0
        Accessible.name: description
        ToolTip.visible: hovered
        ToolTip.text: description
        contentItem: Item {
            LineIcon {
                anchors.centerIn: parent
                width: 18
                height: 18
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

    // 歌词气泡：悬浮于进度条上方，点击进入沉浸页
    Button {
        id: lyricBubble
        anchors.horizontalCenter: capsule.horizontalCenter
        anchors.bottom: capsule.top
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
            LineIcon { name: "music"; color: theme.accentDeep; Layout.preferredWidth: 15; Layout.preferredHeight: 15 }
            Label {
                text: bar.bubbleText
                textFormat: Text.PlainText
                color: bar.controlInk
                font.weight: Font.DemiBold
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
                    shadowColor: Qt.rgba(0, 0, 0, theme.elevation3.alpha)
                    shadowBlur: theme.elevation3.blur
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

    Item {
        id: capsule
        objectName: "playbackCapsule"
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: bar.restingBottomInset + 5 * bar.stageBlend
        readonly property real availableWidth: Math.max(0, bar.width - 2 * bar.capsuleInset)
        width: availableWidth + (Math.min(1120, availableWidth) - availableWidth) * bar.stageBlend
        height: bar.restingCapsuleHeight + 4 * bar.stageBlend
        readonly property real corner: Math.min(height / 2, theme.radiusLg + 6 * bar.stageBlend)

        ShaderEffectSource {
            id: glassSample
            sourceItem: bar.glassSource
            sourceRect: {
                if (!bar.glassSource) return Qt.rect(0, 0, 1, 1)
                // Read the anchored geometry so this crop follows capsule movement and resizing.
                const origin = bar.parent.mapToItem(bar.glassSource, bar.x + capsule.x, bar.y + capsule.y)
                return Qt.rect(origin.x, origin.y, capsule.width, capsule.height)
            }
            visible: false
        }
        Rectangle { id: glassMask; anchors.fill: parent; radius: capsule.corner; visible: false; layer.enabled: true }
        MultiEffect {
            anchors.fill: parent
            source: glassSample
            visible: bar.glassSource !== null && bar.stageBlend > 0
            opacity: bar.stageBlend * (1 - theme.glassOpacity)
            maskEnabled: true
            maskSource: glassMask
            blurEnabled: true
            blurMax: 32
            blur: 0.85
            saturation: 0.2
            autoPaddingEnabled: false
        }
        Rectangle {
            anchors.fill: parent
            radius: capsule.corner
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.alpha(theme.bgContent, theme.glassOpacity) }
                GradientStop { position: 1; color: Qt.alpha(theme.bgContent, theme.glassOpacity * 0.88) }
            }
            border.color: bar.expanded ? Qt.alpha(theme.bgContent, 0.94) : Qt.alpha(theme.text1, 0.08)
            layer.enabled: true
            layer.effect: MultiEffect {
                shadowEnabled: true
                shadowColor: Qt.alpha(theme.text1, 0.15)
                shadowBlur: 0.8
                shadowVerticalOffset: 4
            }
        }

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: bar.coverInset
            anchors.rightMargin: 12
            spacing: 10

            RowLayout {
                Layout.preferredWidth: 68 + (Math.min(210, capsule.width * 0.205) - 68) * (1 - bar.stageBlend)
                Layout.minimumWidth: 68
                spacing: 8

                Button {
                    id: coverTile
                    visible: !bar.expanded
                    Layout.preferredWidth: bar.restingCoverSize
                    Layout.preferredHeight: Layout.preferredWidth
                    padding: 0
                    opacity: bar.coverInFlight ? 0 : 1
                    enabled: bar.controller.currentEntryId !== 0
                    Accessible.name: bar.expanded ? "收起沉浸播放" : "展开沉浸播放"
                    onClicked: bar.openImmersive()
                    background: Item {} // CoverArtwork owns the rounded background.
                    contentItem: Item {
                        CoverArtwork {
                            anchors.fill: parent
                            source: bar.controller.coverThumbnail
                            decodeWidth: 112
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
                    visible: !bar.expanded || bar.controller.state === "failed"
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        Layout.fillWidth: true
                        text: bar.expanded && bar.controller.title.includes(" · ")
                            ? bar.controller.title.split(" · ").pop() : bar.controller.title || "未在播放"
                        font.pixelSize: theme.body
                        font.weight: Font.DemiBold
                        color: bar.controller.title ? bar.controlInk : theme.text2
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                    }
                    RowLayout {
                        visible: !!bar.controller.artist
                        Layout.fillWidth: true
                        spacing: 5
                        SourceBadge {
                            provider: (bar.controller.currentKey || "").split(":")[0]
                            visible: !!provider
                            Layout.preferredWidth: 14
                            Layout.preferredHeight: 14
                        }
                        Label {
                            text: bar.controller.artist || ""
                            Layout.fillWidth: true
                            font.pixelSize: theme.caption
                            color: bar.controlMuted
                            elide: Text.ElideRight
                            textFormat: Text.PlainText
                        }
                    }
                    // 加载较久时的状态提示（正在加载 / 正在恢复播放），不与失败提示同时出现。
                    Label {
                        objectName: "playerHint"
                        Layout.fillWidth: true
                        visible: text.length > 0 && bar.controller.state !== "failed"
                        text: bar.controller.loadingHint ?? ""
                        font.pixelSize: theme.caption
                        color: theme.text2
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                    }
                    Label {
                        objectName: "playerError"
                        Layout.fillWidth: true
                        visible: bar.controller.state === "failed" && bar.controller.message.length > 0
                        text: bar.controller.message
                        font.pixelSize: theme.caption
                        color: theme.danger
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                    }
                }

                HeartButton {
                    readonly property bool music: /^(netease|qqmusic):/.test(bar.controller.currentKey || "")
                    visible: music || bar.controller.currentBvid.length > 0
                    iconSize: 18
                    marked: music ? bar.controller.favoriteIds.includes(bar.controller.currentKey) : bar.controller.isFavorite(bar.controller.currentBvid, bar.controller.currentCid, bar.controller.favoriteIds, bar.controller.firstPartIds)
                    description: marked ? "取消喜欢这首歌" : "喜欢这首歌"
                    onClicked: music ? bar.controller.toggleTrackFavorite(bar.controller.currentKey, bar.controller.title, bar.controller.artist, bar.controller.cover) : bar.controller.toggleFavorite(bar.controller.currentBvid, bar.controller.currentCid, bar.controller.title, bar.controller.artist, bar.controller.cover)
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
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8

                Item {
                    Layout.preferredWidth: transport.width + 2 * (orderButton.width + 3)
                    Layout.preferredHeight: playToggle.implicitHeight

                    Row {
                        id: transport
                        anchors.centerIn: parent
                        spacing: 3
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
                            implicitWidth: 40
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
                        anchors.rightMargin: 3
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
                        anchors.leftMargin: 3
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
                        Layout.preferredWidth: Math.max(35, implicitWidth)
                        horizontalAlignment: Text.AlignRight
                        text: theme.formatTime(seek.pressed ? seek.value : (bar.controller.media ? bar.controller.media.position : 0))
                        font.pixelSize: theme.caption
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
                        readonly property real duration: bar.controller.recoveryDuration || bar.controller.media?.duration || 0
                        to: Math.max(1, duration)
                        enabled: bar.controller.recoveryDuration > 0 || (bar.controller.media && bar.controller.media.seekable)
                        Accessible.name: "播放进度"
                        property real requestedPosition: 0
                        background: Rectangle {
                            y: (seek.height - height) / 2
                            width: seek.availableWidth
                            height: seek.hovered || seek.pressed ? 6 : 4
                            radius: height / 2
                            Behavior on height { enabled: bar.motionEnabled; NumberAnimation { duration: 140; easing.type: Easing.OutCubic } }
                            color: bar.expanded ? Qt.alpha(theme.text1, 0.17) : theme.bgInset
                            Rectangle { height: parent.height; width: parent.width * seek.visualPosition; radius: height / 2; color: theme.accent }
                        }
                        handle: Rectangle {
                            x: seek.visualPosition * (seek.availableWidth - width)
                            y: (seek.height - height) / 2
                            width: 12
                            height: 12
                            radius: width / 2
                            visible: seek.enabled
                            color: theme.accent
                            scale: seek.hovered || seek.pressed || seek.visualFocus ? 1 : 0.65
                            Behavior on scale { enabled: bar.motionEnabled; NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
                            border.width: seek.visualFocus ? 2 : 1
                            border.color: seek.visualFocus ? bar.controlInk : theme.bgContent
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
                        Layout.preferredWidth: Math.max(35, implicitWidth)
                        text: seek.duration > 0 ? theme.formatTime(seek.duration) : "--:--"
                        font.pixelSize: theme.caption
                        font.family: theme.numericFont
                        font.weight: Font.Medium
                        font.letterSpacing: 0.3
                        color: bar.controlMuted
                    }
                }
            }

            Row {
                Layout.alignment: Qt.AlignVCenter
                spacing: 2
                component DockButton: Button {
                    id: dock
                    property bool marked: false
                    width: 32
                    height: 32
                    ToolTip.visible: hovered
                    ToolTip.text: Accessible.name
                    contentItem: Label {
                        text: dock.text
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        font.pixelSize: theme.caption
                        font.weight: Font.DemiBold
                        color: dock.marked ? theme.accentDeep : bar.controlMuted
                    }
                    background: Rectangle {
                        radius: height / 2
                        color: dock.marked ? theme.accentSoft : dock.hovered ? theme.bgHover : "transparent"
                        border.width: dock.visualFocus ? 1 : 0
                        border.color: theme.accentDeep
                    }
                }
                TransportButton {
                    id: commentsButton
                    implicitWidth: 32
                    implicitHeight: 32
                    visible: bar.controller.currentBvid.length > 0
                    symbol: "comment"
                    description: bar.commentsOpen ? "收起视频评论" : "查看视频评论"
                    emphasized: bar.commentsOpen
                    onClicked: bar.showComments()
                }
                DockButton {
                    visible: !(bar.controller.currentKey || "").includes(":mv:")
                    text: "词"
                    marked: bar.floatingLyricsOpen
                    enabled: bar.controller.currentEntryId !== 0
                    Accessible.name: bar.floatingLyricsOpen ? "关闭桌面歌词" : "开启桌面歌词"
                    onClicked: bar.toggleFloatingLyrics()
                }
                DockButton {
                    objectName: "subtitleToggle"
                    visible: bar.expanded && bar.controller.currentBvid.length > 0
                    text: bar.controller.subtitlesBusy ? "…" : theme.subtitleKind(bar.controller.subtitleLanguage)
                    marked: bar.controller.subtitlesEnabled
                    Accessible.name: bar.controller.subtitlesEnabled ? "关闭字幕" : "开启 B 站字幕"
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
    }
}
