import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Effects
import QtMultimedia

Item {
    id: stage
    required property QtObject controller
    Theme { id: theme }
    LyricTypography { id: typeface }
    property alias lyricTypography: typeface
    readonly property alias glassSource: glassBackdrop
    readonly property rect transitionCoverRect: Qt.rect(artwork.x + recordLabel.x, artwork.y + recordLabel.y, recordLabel.width, recordLabel.height)
    readonly property string provider: (controller.currentKey || "").split(":")[0]
    readonly property bool music: provider === "qqmusic" || provider === "netease"
    readonly property string sourceName: provider === "qqmusic" ? "QQ 音乐" : provider === "netease" ? "网易云音乐" : "哔哩哔哩"
    readonly property string emptyStatus: platformVideo ? "视频版本暂无独立歌词" : controller.lyricStatus || (music ? "当前版本暂无同步歌词" :
        controller.currentBvid ? "开启 AI 可显示 B 站字幕" : "")
    readonly property string trackKey: controller.currentKey || ""
    readonly property bool platformVideo: music && trackKey.includes(":mv:")
    onTrackKeyChanged: {
        videoChoices.close()
        if (!trackKey.startsWith("bilibili:")) videoMode = trackKey.includes(":mv:")
    }
    property bool lyricsVisible: true
    property bool motionEnabled: true
    property int lyricSizeOffset: 0
    readonly property int lyricSize: Math.round(Math.max(19, Math.min(22, compositionWidth * 0.017))) + lyricSizeOffset
    readonly property int lyricLineHeight: Math.round(lyricSize * 1.48)
    readonly property string metadataFont: typeface.familyFor(controller.title + " " + controller.artist, "")
    property int toolsRightInset: 28
    property real panelInset: 0
    property bool collectionOpen: false
    readonly property real compositionWidth: width - panelInset
    property int windowInset: 0
    property int captionInset: 0
    property bool previewAvailable: enabled
    property bool videoMode: false
    readonly property bool videoRequested: previewAvailable && videoMode && (platformVideo || controller.currentBvid.length > 0)
    readonly property bool cinema: platformVideo && videoReady
    readonly property bool videoReady: videoRequested && controller.videoPreview.ready
    property real videoBlend: videoReady ? 1 : 0
    Behavior on videoBlend {
        enabled: stage.motionEnabled
        NumberAnimation { duration: 230; easing.type: Easing.InOutQuad }
    }
    readonly property bool previewRequested: previewAvailable && videoMode && !!controller.currentBvid && !trackKey.includes(":mv:")
    onPreviewRequestedChanged: controller.setVideoPreviewActive(previewRequested)
    property bool browsingLyrics: false
    function seekToLyric(index, resume = false) {
        const rows = timeline
        if (index < 0 || index >= rows.length) return
        controller.seek(Math.max(0, rows[index].ms + ThemePalette.lyricOffsetMs))
        if (resume && !controller.playIntent) controller.togglePlay()
        followCurrentLine()
    }
    property real discAngle: 0
    FrameAnimation {
        running: stage.motionEnabled && stage.visible && !stage.videoReady && stage.controller.media.playbackState === MediaPlayer.PlayingState
        onTriggered: stage.discAngle = (stage.discAngle + Math.min(frameTime, 0.08) * 15) % 360
    }
    property real footerHeight: 84
    property real reveal: 1
    readonly property real detailOpacity: Math.max(0, (reveal - 0.32) / 0.68)
    clip: true
    property bool coverInFlight: false
    signal collapse()
    signal showCollection()
    signal showLogin()
    function focusCollapse() { collapseButton.forceActiveFocus() }
    function focusCollection() { collectionButton.forceActiveFocus() }
    function followCurrentLine() {
        browsingLyrics = false
        resumeLyrics.stop()
        lyrics.currentIndex = activeLine
        if (activeLine >= 0) lyrics.positionViewAtIndex(activeLine, ListView.SnapPosition)
    }
    readonly property int activeLine: {
        const rows = controller.lyricRows
        const ms = controller.media.position - Math.max(-5000, Math.min(5000, ThemePalette.lyricOffsetMs))
        let lo = 0, hi = rows.length
        while (lo < hi) {
            const mid = (lo + hi) >> 1
            if (rows[mid].ms <= ms) lo = mid + 1
            else hi = mid
        }
        const line = rows[lo - 1]
        return line && (line.endMs === undefined || ms < line.endMs) ? lo - 1 : -1
    }
    readonly property string activeText: controller.lyricRows[activeLine]?.text ?? ""
    readonly property string activeTranslation: controller.lyricRows[activeLine]?.translation ?? ""
    readonly property string desktopText: activeTranslation ? activeText + "\n" + activeTranslation : activeText
    readonly property var timeline: controller.lyricRows
    onTimelineChanged: if (browsingLyrics) followCurrentLine()
    onActiveLineChanged: if (!browsingLyrics && activeLine >= 0) lyrics.currentIndex = activeLine
    onVisibleChanged: if (visible) followCurrentLine()
    Timer { id: resumeLyrics; interval: 3000; onTriggered: stage.followCurrentLine() }

    Item {
        id: glassBackdrop
        anchors.fill: parent
        clip: true
        Rectangle {
            anchors.fill: parent
            gradient: Gradient {
                GradientStop { position: 0; color: theme.stageTop }
                GradientStop { position: 1; color: theme.heroLight }
            }
        }
        Image {
            id: backdrop
            anchors.fill: parent
            anchors.margins: -128
            source: stage.controller.cover
            sourceSize: Qt.size(144, 144)
            asynchronous: true
            fillMode: Image.PreserveAspectCrop
            visible: false
            // Blur a small texture so broad color fields survive without a sharp cover.
            layer.enabled: true
            layer.textureSize: Qt.size(256, 192)
        }
        MultiEffect {
            anchors.fill: backdrop
            source: backdrop
            autoPaddingEnabled: false
            blurEnabled: true
            blurMax: 64
            blurMultiplier: 1.8
            blur: 1
            saturation: -0.32
            opacity: backdrop.status === Image.Ready ? 0.82 : 0
            Behavior on opacity { enabled: stage.motionEnabled; NumberAnimation { duration: 600 } }
        }
        Rectangle {
            anchors.fill: parent
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.alpha(theme.heroLight, 0.74) }
                GradientStop { position: 0.52; color: Qt.alpha(theme.bgContent, 0.6) }
                GradientStop { position: 1; color: Qt.alpha(theme.stageTop, 0.78) }
            }
        }
        Rectangle {
            anchors.fill: parent
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: Qt.alpha(theme.bgContent, 0.48) }
                GradientStop { position: 0.65; color: Qt.alpha(theme.bgContent, 0) }
            }
        }
    }
    component StageButton: Button {
        id: actionButton
        implicitWidth: 35
        implicitHeight: 29
        padding: 0
        ToolTip.visible: hovered
        ToolTip.text: Accessible.name
        contentItem: Label {
            text: actionButton.text
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            color: actionButton.checked ? theme.accentDeep : actionButton.enabled ? theme.text1 : theme.text3
        }
        background: Rectangle {
            radius: height / 2
            color: actionButton.hovered || actionButton.visualFocus ? Qt.alpha(theme.bgContent, 0.9) : Qt.alpha(theme.bgContent, 0.82)
            border.width: actionButton.visualFocus ? 2 : 1
            border.color: actionButton.checked || actionButton.visualFocus ? theme.accentDeep : Qt.alpha("white", 0.85)
        }
    }
    ToolButton {
        id: collapseButton
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.leftMargin: stage.windowInset ? 68 : 16
        anchors.topMargin: stage.captionInset + (stage.windowInset ? 1 : 12)
        width: 30
        height: 26
        padding: 0
        opacity: stage.detailOpacity
        Accessible.name: "收起沉浸播放"
        ToolTip.visible: hovered
        ToolTip.text: "收起 (Esc)"
        contentItem: Item {
            LineIcon { anchors.centerIn: parent; width: 15; height: 15; name: "down"; color: theme.text2 }
        }
        background: Rectangle {
            radius: 6
            color: collapseButton.hovered ? theme.bgHover : "transparent"
            border.width: collapseButton.visualFocus ? 1 : 0
            border.color: theme.accentDeep
        }
        onClicked: stage.collapse()
    }

    ColumnLayout {
        anchors.left: parent.left
        anchors.leftMargin: stage.cinema ? (stage.compositionWidth-videoFrame.width)/2 : Math.min(96, stage.compositionWidth * 0.07)
        anchors.top: parent.top
        anchors.topMargin: stage.cinema ? videoFrame.y-82 : Math.max(stage.captionInset + 48, 78, stage.height * 0.12)
        anchors.bottom: parent.bottom
        anchors.bottomMargin: stage.footerHeight + 30
        width: stage.cinema ? videoFrame.width : stage.compositionWidth * 0.55 - anchors.leftMargin - (stage.panelInset ? 22 : 44)
        opacity: stage.detailOpacity
        spacing: 8

        Label {
            Layout.fillWidth: true
            text: !stage.music && stage.controller.title.includes(" · ") ? stage.controller.title.split(" · ").pop() : stage.controller.title
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            maximumLineCount: stage.cinema ? 1 : 2
            elide: Text.ElideRight
            color: theme.text1
            font.pixelSize: stage.cinema ? 24 : Math.round(Math.max(27, Math.min(42, stage.compositionWidth * 0.032)))
            font.family: stage.metadataFont
            font.contextFontMerging: true
            font.weight: Font.Bold
        }
        RowLayout {
            objectName: "uploaderLine"
            Layout.fillWidth: true
            visible: stage.controller.artist.length > 0
            spacing: 7
            SourceBadge {
                visible: stage.music
                provider: stage.provider
                Layout.preferredWidth: 18
                Layout.preferredHeight: 18
            }
            Label {
                visible: stage.music
                objectName: "lyricProvider"
                text: stage.sourceName + (stage.platformVideo ? "  ·  视频" : "  ·  歌手")
                color: theme.text2
                font.pixelSize: theme.caption
            }
            Label {
                visible: !stage.music
                text: "UP"
                color: theme.text2
                font.pixelSize: 10
                font.weight: Font.DemiBold
                leftPadding: 4
                rightPadding: 4
                topPadding: 1
                bottomPadding: 1
                background: Rectangle { radius: 4; color: "transparent"; border.color: Qt.alpha(theme.text2, 0.55) }
            }
            Label {
                Layout.fillWidth: true
                text: stage.controller.artist
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: theme.text2
                font.pixelSize: theme.body
                font.weight: Font.Medium
                font.family: stage.metadataFont
                font.contextFontMerging: true
            }
            Label {
                visible: !stage.music && lyrics.visible && stage.compositionWidth >= 720
                text: theme.subtitleKind(stage.controller.subtitleLanguage) + " 字幕"
                font.pixelSize: theme.caption
                font.weight: Font.Medium
                color: theme.text2
                leftPadding: 8
                rightPadding: 8
                topPadding: 3
                bottomPadding: 3
                background: Rectangle { radius: height / 2; color: Qt.alpha(theme.bgContent, 0.45) }
            }
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.topMargin: 12

            ListView {
                id: lyrics
                objectName: "lyricsView"
                anchors.fill: parent
                visible: stage.lyricsVisible && count > 0
                boundsBehavior: Flickable.StopAtBounds
                clip: true
                model: stage.controller.lyricRows
                currentIndex: -1
                topMargin: preferredHighlightBegin
                bottomMargin: preferredHighlightBegin
                preferredHighlightBegin: Math.max(0, (height - stage.lyricLineHeight - 16) / 2)
                preferredHighlightEnd: preferredHighlightBegin + 1
                highlightRangeMode: stage.browsingLyrics ? ListView.NoHighlightRange : ListView.ApplyRange
                highlight: Item {}
                highlightMoveDuration: stage.motionEnabled ? 300 : 0
                highlightMoveVelocity: -1
                layer.enabled: visible
                layer.effect: MultiEffect {
                    autoPaddingEnabled: false
                    maskEnabled: true
                    maskSource: lyricMask
                    maskThresholdMin: 0.5
                    maskSpreadAtMin: 1
                }
                WheelHandler {
                    blocking: false
                    onWheel: {
                        stage.browsingLyrics = true
                        resumeLyrics.restart()
                    }
                }
                onDraggingChanged: {
                    if (dragging) {
                        stage.browsingLyrics = true
                        resumeLyrics.stop()
                    } else if (stage.browsingLyrics) resumeLyrics.restart()
                }
                delegate: Item {
                    id: row
                    required property int index
                    required property var modelData
                    readonly property string typeFamily: typeface.familyFor(modelData.text, stage.controller.subtitleLanguage)
                    readonly property bool current: index === stage.activeLine
                    property real emphasis: current ? 1 : 0
                    property real surroundingOpacity: hover.hovered ? 0.9 : stage.browsingLyrics || stage.activeLine < 0 ? 0.76 : 0.46
                    width: lyrics.width
                    height: Math.max(stage.lyricLineHeight, line.implicitHeight) + 16
                    Accessible.role: Accessible.Button
                    Accessible.name: modelData.text
                    Accessible.onPressAction: stage.seekToLyric(index)
                    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
                    TapHandler { onTapped: stage.seekToLyric(row.index) }
                    Behavior on emphasis {
                        enabled: stage.motionEnabled
                        NumberAnimation { duration: 280; easing.type: Easing.OutCubic }
                    }
                    Behavior on surroundingOpacity {
                        enabled: stage.motionEnabled
                        NumberAnimation { duration: 280; easing.type: Easing.OutCubic }
                    }

                    Text {
                        id: line
                        // Keep wrapping fixed when the active line grows, including multi-line lyrics.
                        width: Math.floor(row.width / 1.07)
                        anchors.verticalCenter: parent.verticalCenter
                        transformOrigin: Item.Left
                        scale: 1 + 0.07 * row.emphasis
                        opacity: row.surroundingOpacity + (1 - row.surroundingOpacity) * row.emphasis
                        color: theme.text1
                        font.weight: Font.DemiBold
                        text: row.modelData.translation ? row.modelData.text + "\n" + row.modelData.translation : row.modelData.text
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        lineHeightMode: Text.FixedHeight
                        lineHeight: stage.lyricLineHeight
                        font.family: row.typeFamily
                        font.pixelSize: stage.lyricSize
                        font.letterSpacing: 0.1
                        font.contextFontMerging: true
                        // Distance-field glyphs stay sharp when the list is composited through its fade mask.
                        renderType: Text.QtRendering
                        Accessible.ignored: true
                    }
                }
            }
            Rectangle {
                id: lyricMask
                anchors.fill: parent
                visible: false
                layer.enabled: true
                gradient: Gradient {
                    GradientStop { position: 0; color: "transparent" }
                    GradientStop { position: 0.14; color: "black" }
                    GradientStop { position: 0.84; color: "black" }
                    GradientStop { position: 1; color: "transparent" }
                }
            }
            Column {
                anchors.left: parent.left
                anchors.right: parent.right
                y: Math.max(0, lyrics.preferredHighlightBegin)
                visible: !stage.platformVideo && !lyrics.count && (stage.lyricsVisible || stage.controller.subtitleNeedsLogin)
                spacing: 10
                Label {
                    width: parent.width
                    text: stage.emptyStatus
                    color: theme.text2
                    font.pixelSize: theme.body
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                }
                MuseaButton {
                    visible: stage.music && !stage.controller.subtitlesBusy
                    text: "重新读取歌词"
                    onClicked: stage.controller.refreshSubtitles()
                }
                MuseaButton {
                    visible: !stage.music && stage.controller.subtitleNeedsLogin
                    text: stage.controller.accountName ? "B 站账号" : "扫码登录 B 站"
                    emphasis: "primary"
                    onClicked: stage.showLogin()
                }
            }
            MuseaButton {
                objectName: "lyricSeekPreview"
                readonly property int selectedIndex: {
                    const probeY = lyrics.contentY + lyrics.height * 0.5
                    const found = lyrics.indexAt(12, probeY)
                    return found >= 0 ? found : -1
                }
                anchors.left: parent.left
                anchors.leftMargin: -76
                anchors.verticalCenter: parent.verticalCenter
                width: 70
                visible: lyrics.visible && stage.browsingLyrics && selectedIndex >= 0
                text: "▶  " + theme.formatTime(selectedIndex >= 0 ? stage.controller.lyricRows[selectedIndex].ms : 0)
                Accessible.name: "从这句歌词开始播放"
                onClicked: stage.seekToLyric(selectedIndex, true)
                z: 4
            }
            MuseaButton {
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                visible: lyrics.visible && stage.browsingLyrics
                text: "回到当前"
                onClicked: stage.followCurrentLine()
            }
        }
    }

    Rectangle {
        id: artwork
        anchors.top: parent.top
        anchors.topMargin: (stage.height - stage.footerHeight - height) / 2
        anchors.right: parent.right
        anchors.rightMargin: stage.panelInset + (stage.compositionWidth * 0.49 - width) / 2
        width: Math.min((stage.height - stage.footerHeight) * 0.78, stage.compositionWidth * 0.415)
        height: width
        radius: width / 2
        border.width: 1
        border.color: "#66101418"
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: "#141719" }
            GradientStop { position: 0.24; color: "#35383b" }
            GradientStop { position: 0.49; color: "#111315" }
            GradientStop { position: 0.78; color: Qt.tint("#242629", Qt.alpha(theme.record, 0.22)) }
            GradientStop { position: 1; color: "#101215" }
        }
        opacity: stage.coverInFlight ? 0 : 1 - stage.videoBlend
        layer.enabled: opacity > 0
        layer.effect: MultiEffect {
            shadowEnabled: true
            shadowColor: Qt.alpha(theme.text1, 0.27)
            shadowBlur: 0.9
            shadowVerticalOffset: 16
        }
        Repeater {
            model: 32
            Rectangle {
                required property int index
                anchors.centerIn: parent
                width: artwork.width * (0.98 - index * 0.0087)
                height: width
                radius: width / 2
                color: "transparent"
                border.color: index % 6 === 0 ? "#24ffffff" : "#10ffffff"
            }
        }
        Rectangle {
            anchors.centerIn: parent
            width: recordLabel.width + 10
            height: width
            radius: width / 2
            color: "#121415"
            border.color: "#40ffffff"
        }
        CoverArtwork {
            id: recordLabel
            anchors.centerIn: parent
            width: parent.width * 0.67
            height: width
            radius: width / 2
            rotation: stage.discAngle
            source: stage.controller.cover
            decodeWidth: 800
        }
    }

    Rectangle {
        id: videoFrame
        objectName: "immersiveVideoFrame"
        anchors.right: parent.right
        // 独立 MV 自带音轨，画面居中；B 站预览沿用左侧字幕和右侧视频。
        anchors.rightMargin: stage.panelInset + (stage.platformVideo ? (stage.compositionWidth-width)/2 : 30)
        y: stage.platformVideo ? (stage.height-stage.footerHeight-height+108)/2 :
            Math.max(stage.windowInset + 24, (stage.height - stage.footerHeight - height) * 0.5)
        width: stage.platformVideo ? Math.min(stage.compositionWidth-202,(stage.height-stage.footerHeight-164)*16/9)
            : stage.compositionWidth * 0.44 - 24
        height: stage.platformVideo ? width * 9/16 : Math.min(width * 9 / 16, (stage.height - stage.footerHeight) * 0.54)
        radius: 18
        color: "#15212d"
        opacity: stage.videoBlend
        visible: opacity > 0
        layer.enabled: visible
        layer.effect: MultiEffect { maskEnabled: true; maskSource: videoMask }
        VideoOutput {
            id: videoOutput
            anchors.fill: parent
            fillMode: VideoOutput.PreserveAspectFit
            endOfStreamPolicy: VideoOutput.KeepLastFrame
            Component.onCompleted: stage.controller.videoPreview.attachSink(videoSink)
        }
    }
    Rectangle { id: videoMask; anchors.fill: videoFrame; radius: videoFrame.radius; visible: false; layer.enabled: stage.videoBlend > 0 }

    MuseaButton {
        id: relatedVideo
        objectName: "relatedVideo"
        visible: stage.music
        anchors.right: parent.right
        anchors.rightMargin: stage.toolsRightInset
        anchors.bottom: parent.bottom
        anchors.bottomMargin: stage.footerHeight + 24
        text: "相关视频"
        onClicked: videoChoices.open()
    }
    Popup {
        id: videoChoices
        width: Math.min(416,stage.width-40)
        height: Math.min(440,stage.height-stage.footerHeight-62)
        x: Math.max(12,stage.width-stage.toolsRightInset-width)
        y: relatedVideo.y-height-10
        padding: 16
        property var results: []
        property var request: 0
        property string message: ""
        background: Rectangle { radius: theme.radiusCard; color: theme.bgContent; border.color: theme.divider }
        onOpened: {
            results = []
            message = ""
            const title = stage.controller.title.split(/[（(【]/)[0].trim()
            const author = stage.controller.artist.split(" / ")[0]
            request = stage.controller.browseMusic(stage.provider,"videos",(author+" "+title).trim().slice(0,110))
        }
        onClosed: request = 0
        Connections {
            target: stage.controller
            ignoreUnknownSignals: true
            function onCatalogReady(request,id,kind,items,error) {
                if (!videoChoices.visible || request !== videoChoices.request || kind !== "videos" || id !== stage.provider) return
                videoChoices.request = 0
                videoChoices.results = items.filter(r => r.key !== stage.trackKey)
                videoChoices.message = error || (videoChoices.results.length ? "" : "没有找到相关视频")
            }
        }
        contentItem: ColumnLayout {
            Label {text:stage.sourceName+" · 相关视频";font.weight:Font.DemiBold;color:theme.text1;font.pixelSize:theme.title}
            Label {text:"选择后播放视频版本，使用视频原声";color:theme.text2;font.pixelSize:theme.caption}
            ListView {
                id: matches
                clip:true
                Layout.fillWidth:true
                Layout.fillHeight:true
                model: videoChoices.results
                SkeletonRows {anchors.fill:parent; visible: !!videoChoices.request;kind:"search"}
                Label {anchors.centerIn:parent;text:videoChoices.message; color:theme.text2}
                ScrollBar.vertical: MuseaScrollBar {}
                delegate: ItemDelegate {
                    id: option
                    required property var modelData
                    width: matches.width
                    height: 70
                    onClicked: {videoChoices.close();stage.controller.playSongs([modelData])}
                    contentItem: RowLayout {
                        CoverArtwork {Layout.preferredWidth:84;Layout.preferredHeight:48;source:option.modelData.cover}
                        ColumnLayout {
                            Layout.fillWidth:true
                            Label {Layout.fillWidth:true;elide:Text.ElideRight;textFormat:Text.PlainText;text:option.modelData.title;color:theme.text1}
                            Label {Layout.fillWidth:true;elide:Text.ElideRight;textFormat:Text.PlainText;text:option.modelData.author+"  "+option.modelData.duration;color:theme.text2;font.pixelSize:theme.caption}
                        }
                    }
                }
            }
        }
    }

    StageButton {
        id: videoToggle
        objectName: "videoToggle"
        anchors.right: parent.right
        anchors.rightMargin: stage.toolsRightInset
        anchors.bottom: stage.platformVideo ? relatedVideo.top : collectionButton.top
        anchors.bottomMargin: 8
        opacity: stage.detailOpacity
        visible: stage.platformVideo || stage.controller.currentBvid.length > 0
        Accessible.name: stage.videoMode ? "显示封面" : "播放原视频"
        checked: stage.videoMode
        contentItem: Item {
            LineIcon {
                anchors.centerIn: parent
                width: 16
                height: 16
                name: stage.videoMode ? "artwork" : "video"
                color: stage.videoMode ? theme.accentDeep : theme.text2
            }
        }
        onClicked: stage.videoMode = !stage.videoMode
    }

    Pane {
        anchors.right: videoToggle.left
        anchors.rightMargin: 8
        anchors.verticalCenter: videoToggle.verticalCenter
        width: Math.min(implicitWidth, stage.width * 0.33)
        padding: 8
        visible: stage.previewRequested && !stage.videoReady
        background: Rectangle { color: Qt.alpha(theme.bgContent, 0.91); radius: 9 }
        contentItem: ColumnLayout {
            spacing: 4
            Label {
                Layout.fillWidth: true
                text: stage.controller.videoPreviewError || "正在同步画面…"
                textFormat: Text.PlainText
                color: theme.text2
                font.pixelSize: theme.caption
                wrapMode: Text.Wrap
            }
            MuseaButton {
                visible: stage.controller.videoPreviewError.length > 0
                text: "重试"
                emphasis: "quiet"
                onClicked: stage.controller.retryVideoPreview()
            }
        }
    }

    StageButton {
        id: collectionButton
        anchors.right: parent.right
        anchors.rightMargin: stage.toolsRightInset
        anchors.bottom: parent.bottom
        anchors.bottomMargin: stage.footerHeight + 26
        opacity: stage.detailOpacity
        text: "集"
        checked: stage.collectionOpen
        Accessible.name: checked ? "收起选集" : "查看选集"
        visible: stage.controller.currentBvid.length > 0
        onClicked: stage.showCollection()
    }
}
