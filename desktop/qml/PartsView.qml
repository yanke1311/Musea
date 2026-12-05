import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Layouts

ColumnLayout {
    id: pane
    required property QtObject controller
    signal closeRequested()
    property string bvid: ""
    property string fallbackTitle: ""
    property var video: ({})
    property var rows: []
    property var request: 0
    property string error: ""
    readonly property bool hasParts: rows.length > 0
    readonly property int activeIndex: bvid === controller.currentBvid
        ? rows.findIndex(row => row.cid === controller.currentCid) : -1
    spacing: 12
    Theme { id: theme }

    function inspect(id, title) {
        bvid = id
        fallbackTitle = title
        video = ({})
        rows = []
        error = ""
        request = controller.inspectParts(id)
    }

    function locateCurrent() {
        if (activeIndex < 0) return
        list.forceLayout()
        list.currentIndex = activeIndex
        list.positionViewAtIndex(activeIndex, ListView.Center)
    }

    Connections {
        target: pane.controller
        function onPartsAvailable(request, video, rows, error) {
            if (request !== pane.request) return
            pane.request = 0
            pane.video = video
            pane.rows = rows
            pane.error = error
            list.positionViewAtBeginning()
            list.currentIndex = rows.length > 0 ? 0 : -1
            Qt.callLater(pane.locateCurrent)
        }
    }

    component CollectionButton: Button {
        id: action
        property bool primary: false
        implicitHeight: 32
        leftPadding: 12
        rightPadding: 12
        font.pixelSize: theme.caption
        font.weight: Font.Medium
        contentItem: Label {
            text: action.text
            font: action.font
            color: action.enabled ? theme.text1 : theme.text2
            verticalAlignment: Text.AlignVCenter
            horizontalAlignment: Text.AlignHCenter
        }
        background: Rectangle {
            radius: height / 2
            color: !action.enabled ? theme.bgInset : action.primary ? (action.hovered ? theme.accentHover : theme.accent)
                : action.hovered ? theme.bgHover : theme.bgInset
            border.width: action.visualFocus ? 1 : 0
            border.color: theme.accentDeep
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 12
        Item {
            Layout.preferredWidth: 58
            Layout.preferredHeight: 58
            Rectangle {
                anchors.fill: parent
                radius: theme.radiusCover
                color: theme.accentSoft
                LineIcon { anchors.centerIn: parent; name: "music"; color: theme.accentDeep }
            }
            Image {
                anchors.fill: parent
                source: pane.video.cover || (pane.bvid === pane.controller.currentBvid ? pane.controller.cover : "")
                fillMode: Image.PreserveAspectCrop
                sourceSize.width: 116
                asynchronous: true
                visible: status === Image.Ready
                layer.enabled: visible
                layer.effect: MultiEffect { maskEnabled: true; maskSource: coverMask }
            }
            Rectangle { id: coverMask; anchors.fill: parent; radius: theme.radiusCover; visible: false; layer.enabled: true }
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 4
            Label {
                Layout.fillWidth: true
                text: pane.video.title || pane.fallbackTitle
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                lineHeight: 1.3
                lineHeightMode: Text.ProportionalHeight
                font.pixelSize: 15
                font.weight: Font.DemiBold
                color: theme.text1
                ToolTip.visible: hover.hovered && truncated
                ToolTip.text: text
                HoverHandler { id: hover }
            }
            Label {
                Layout.fillWidth: true
                text: [pane.video.artist, pane.hasParts ? pane.rows.length + " 段" : ""].filter(Boolean).join(" · ")
                textFormat: Text.PlainText
                color: theme.text2
                font.pixelSize: theme.caption
                elide: Text.ElideRight
            }
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 6
        visible: pane.hasParts
        CollectionButton {
            text: pane.rows.length === 1 ? "播放" : "播放全部"
            primary: true
            enabled: !pane.controller.busy
            onClicked: { pane.controller.playResult(pane.bvid); pane.closeRequested() }
        }
        CollectionButton {
            text: pane.rows.length === 1 ? "加入队列" : "全部加入队列"
            enabled: !pane.controller.busy
            onClicked: { pane.controller.enqueueVideo(pane.bvid); pane.closeRequested() }
        }
        Item { Layout.fillWidth: true }
        ToolButton {
            text: "定位当前"
            font.pixelSize: theme.caption
            visible: pane.activeIndex >= 0
            onClicked: { pane.locateCurrent(); list.forceActiveFocus(Qt.TabFocusReason) }
        }
    }

    Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: theme.divider }

    ListView {
        id: list
        objectName: "partEntries"
        Layout.fillWidth: true
        Layout.fillHeight: true
        visible: pane.hasParts
        activeFocusOnTab: true
        keyNavigationEnabled: true
        clip: true
        model: pane.rows
        boundsBehavior: Flickable.StopAtBounds
        currentIndex: -1
        ScrollBar.vertical: MuseaScrollBar {}
        Keys.onReturnPressed: if (currentItem && currentItem.enabled) currentItem.clicked()
        Keys.onEnterPressed: if (currentItem && currentItem.enabled) currentItem.clicked()

        delegate: ItemDelegate {
            id: part
            required property int index
            required property var modelData
            readonly property string title: modelData.name || "第 " + (index + 1) + " 段"
            readonly property bool current: index === pane.activeIndex
            readonly property bool playing: current && pane.controller.state === "playing"
            width: list.width - 8
            height: 43
            leftPadding: 5
            rightPadding: 9
            enabled: !pane.controller.busy
            Accessible.name: (current ? "当前曲目，" : "播放 ") + title + "，第 " + (index + 1) + " 段"
            onClicked: {
                list.currentIndex = index
                pane.controller.playPart(pane.bvid, modelData.cid, index + 1)
            }
            contentItem: RowLayout {
                spacing: 9
                Item {
                    Layout.preferredWidth: 34
                    Layout.preferredHeight: 24
                    Label {
                        anchors.centerIn: parent
                        text: part.index + 1
                        visible: !part.playing && !part.hovered
                        font.pixelSize: theme.caption
                        color: part.current ? theme.accentDeep : theme.text2
                    }
                    LineIcon {
                        anchors.centerIn: parent
                        width: 17
                        height: 17
                        visible: part.playing || part.hovered
                        name: part.playing ? "playing" : "play"
                        color: part.current ? theme.accentDeep : theme.text1
                    }
                }
                Label {
                    Layout.fillWidth: true
                    text: part.title
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: part.current ? theme.accentDeep : theme.text1
                    font.weight: part.current ? Font.DemiBold : Font.Normal
                    ToolTip.visible: part.hovered && truncated
                    ToolTip.delay: 500
                    ToolTip.text: text
                }
                Label {
                    text: part.modelData.duration > 0 ? theme.formatTime(part.modelData.duration * 1000) : ""
                    color: theme.text2
                    font.pixelSize: theme.caption
                }
            }
            background: Rectangle {
                radius: 8
                color: part.pressed ? theme.bgPressed : part.current ? theme.accentSoft
                    : part.hovered ? theme.bgHover : part.index % 2 ? theme.bgWindow : "transparent"
                border.width: part.visualFocus || (list.activeFocus && list.currentIndex === part.index) ? 1 : 0
                border.color: theme.accentDeep
            }
        }
    }

    Item {
        Layout.fillWidth: true
        Layout.fillHeight: true
        visible: !pane.hasParts
        ColumnLayout {
            anchors.centerIn: parent
            width: parent.width - 24
            spacing: 10
            BusyIndicator { Layout.alignment: Qt.AlignHCenter; running: pane.request !== 0; visible: running; palette.dark: theme.accent }
            Label {
                Layout.fillWidth: true
                text: pane.request !== 0 ? "正在加载选集…" : pane.error || "这个视频没有可用选集。"
                textFormat: Text.PlainText
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                color: theme.text2
            }
            CollectionButton {
                Layout.alignment: Qt.AlignHCenter
                visible: pane.error.length > 0
                text: "重试"
                onClicked: pane.inspect(pane.bvid, pane.fallbackTitle)
            }
        }
    }
}
