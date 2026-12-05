import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Layouts

Item {
    id: queueView
    required property QtObject controller
    Theme { id: theme }

    function locateCurrent() {
        const row = controller.currentQueueRow()
        if (row < 0) return
        entries.forceLayout()
        entries.currentIndex = row
        entries.positionViewAtIndex(row, ListView.Center)
    }

    onVisibleChanged: if (visible) Qt.callLater(locateCurrent)
    Component.onCompleted: if (visible) Qt.callLater(locateCurrent)

    function trackName(title) {
        const separator = title.lastIndexOf(" · ")
        return separator >= 0 ? title.slice(separator + 3) : title
    }

    component QueueCover: Item {
        id: artwork
        property url source
        Rectangle {
            anchors.fill: parent
            radius: 8
            color: theme.accentSoft
            LineIcon { anchors.centerIn: parent; name: "music"; color: theme.accentDeep }
        }
        Image {
            id: coverImage
            anchors.fill: parent
            source: artwork.source
            sourceSize.width: 104
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            visible: status === Image.Ready
            layer.enabled: visible
            layer.effect: MultiEffect { maskEnabled: true; maskSource: coverMask }
        }
        Rectangle { id: coverMask; anchors.fill: parent; radius: 8; visible: false; layer.enabled: true }
    }

    ColumnLayout {
        id: queueHeader
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        height: implicitHeight
        spacing: 8

        ItemDelegate {
            id: nowPlaying
            objectName: "queueLocateCurrent"
            Layout.fillWidth: true
            Layout.preferredHeight: 78
            Layout.bottomMargin: 6
            visible: queueView.controller.currentEntryId !== 0
            padding: 12
            Accessible.name: "定位当前曲目：" + queueView.trackName(queueView.controller.title)
            onClicked: {
                queueView.locateCurrent()
                entries.forceActiveFocus(Qt.TabFocusReason)
            }
            background: Rectangle {
                color: nowPlaying.hovered ? theme.bgInset : theme.bgWindow
                border.width: nowPlaying.visualFocus ? 1 : 0
                border.color: theme.accentDeep
                radius: 12
            }
            contentItem: RowLayout {
                spacing: 12
                QueueCover { Layout.preferredWidth: 52; Layout.preferredHeight: 52; source: queueView.controller.cover }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 3
                    Label {
                        text: queueView.controller.state === "playing" ? "正在播放" : "当前曲目"
                        font.pixelSize: theme.caption
                        color: theme.accentDeep
                    }
                    Label {
                        Layout.fillWidth: true
                        text: queueView.trackName(queueView.controller.title)
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        font.weight: Font.DemiBold
                        color: theme.text1
                    }
                }
                Label { text: "定位当前"; font.pixelSize: theme.caption; color: theme.accentDeep }
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 8
            Layout.rightMargin: 8
            Layout.bottomMargin: 8
            Label { text: "共 " + entries.count + " 首"; color: theme.text2; font.pixelSize: theme.caption; font.family: theme.numericFont; font.weight: Font.Medium }
            Label { text: "· " + theme.playOrderNames[queueView.controller.playOrder]; color: theme.text2; font.pixelSize: theme.caption }
            Item { Layout.fillWidth: true }
            ToolButton {
                id: duplicates
                objectName: "queueDuplicates"
                visible: queueView.controller.queueDuplicateCount > 0
                enabled: !queueView.controller.busy
                text: "整理重复 · " + queueView.controller.queueDuplicateCount
                font.pixelSize: theme.caption
                implicitHeight: 28
                onClicked: deduplicateDialog.present(duplicates)
            }
        }
    }

    MuseaDialog {
        id: deduplicateDialog
        objectName: "queueDeduplicateDialog"
        preferredWidth: 404
        title: "移除重复队列条目？"
        primaryText: "移除重复项"
        secondaryText: "取消"
        destructive: true
        primaryEnabled: !queueView.controller.busy && queueView.controller.queueDuplicateCount > 0
        onSubmitted: accept()
        onAccepted: queueView.controller.removeQueueDuplicates()
        contentItem: Label {
            text: "将从播放队列移除 " + queueView.controller.queueDuplicateCount + " 个重复条目。相同视频的同一分 P 保留一条，优先保留当前播放的条目。"
            wrapMode: Text.Wrap
            color: theme.text2
        }
    }

    ListView {
        id: entries
        objectName: "queueEntries"
        anchors.top: queueHeader.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        model: queueView.controller.queue
        clip: true
        activeFocusOnTab: true
        keyNavigationEnabled: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: MuseaScrollBar {}
        spacing: 2
        onHeightChanged: {
            if (visible && currentIndex >= 0 && currentIndex === queueView.controller.currentQueueRow()) {
                Qt.callLater(queueView.locateCurrent)
            }
        }
        Keys.onReturnPressed: if (currentItem && currentItem.enabled) currentItem.clicked()
        Keys.onEnterPressed: if (currentItem && currentItem.enabled) currentItem.clicked()

        Label {
            anchors.centerIn: parent
            visible: entries.count === 0
            text: "队列为空，去搜索或发现页添加曲目"
            color: theme.text2
            font.pixelSize: theme.caption
        }

        delegate: ItemDelegate {
            id: track
            width: entries.width - 8
            height: 54
            padding: 8
            highlighted: model.entryId === queueView.controller.currentEntryId
            enabled: !queueView.controller.busy
            Accessible.name: (highlighted ? "当前曲目，" : "播放 ") + model.title + "，队列第 " + (index + 1) + " 首"
            onClicked: queueView.controller.playRow(index)
            contentItem: RowLayout {
                spacing: 10
                Item {
                    Layout.preferredWidth: queueView.width >= 320 ? 25 : 18
                    Layout.preferredHeight: 24
                    Label {
                        anchors.centerIn: parent
                        visible: !playingGlyph.visible
                        text: index + 1
                        font.pixelSize: theme.caption
                        color: track.highlighted ? theme.accentDeep : theme.text2
                    }
                    LineIcon {
                        id: playingGlyph
                        anchors.centerIn: parent
                        width: 17
                        height: 17
                        name: "playing"
                        visible: track.highlighted && queueView.controller.state === "playing"
                        color: theme.accentDeep
                    }
                }
                QueueCover { Layout.preferredWidth: 38; Layout.preferredHeight: 38; source: model.cover }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        Layout.fillWidth: true
                        text: queueView.trackName(model.title)
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: track.highlighted ? theme.accentDeep : theme.text1
                        font.weight: track.highlighted ? Font.DemiBold : Font.Normal
                    }
                    Label {
                        Layout.fillWidth: true
                        text: model.artist
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: theme.text2
                        font.pixelSize: theme.caption
                    }
                }
                HeartButton {
                    visible: track.hovered || marked
                    marked: queueView.controller.isFavorite(model.bvid, model.cid, queueView.controller.favoriteIds, queueView.controller.firstPartIds)
                    description: marked ? "取消喜欢这首歌" : "喜欢这首歌"
                    onClicked: queueView.controller.toggleFavorite(model.bvid, model.cid, model.title, model.artist, model.cover)
                }
                ToolButton {
                    id: actions
                    Layout.preferredWidth: 32
                    Layout.preferredHeight: 32
                    padding: 0
                    Accessible.name: "队列操作：" + model.title
                    contentItem: Item { LineIcon { anchors.centerIn: parent; name: "more"; color: theme.text2 } }
                    background: Rectangle {
                        radius: width / 2
                        color: actions.hovered ? theme.bgHover : "transparent"
                        border.width: actions.visualFocus ? 1 : 0
                        border.color: theme.accentDeep
                    }
                    onClicked: rowMenu.open()
                    MuseaMenu {
                        id: rowMenu
                        x: actions.width - width
                        y: actions.height
                        MuseaMenuItem { text: "移出队列"; onTriggered: queueView.controller.removeRow(index) }
                    }
                }
            }
            background: Rectangle {
                radius: 8
                color: track.pressed ? theme.bgPressed : track.highlighted ? theme.accentSoft
                    : track.hovered ? theme.bgHover : index % 2 ? theme.bgWindow : "transparent"
                border.width: track.visualFocus || (entries.activeFocus && entries.currentIndex === index) ? 1 : 0
                border.color: theme.accentDeep
            }
        }
    }
}
