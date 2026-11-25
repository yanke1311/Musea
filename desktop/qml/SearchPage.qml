import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Layouts

Item {
    id: searchPage
    signal showParts(string bvid, string title, Item source)
    Theme { id: theme }
    required property QtObject controller

    Rectangle { anchors.fill: parent; color: theme.bgContent }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 0
        spacing: 0

        Label {
            Layout.fillWidth: true
            visible: text.length > 0
            wrapMode: Text.Wrap
            lineHeight: theme.leading
            lineHeightMode: Text.ProportionalHeight
            color: searchPage.controller.searchError.length > 0 ? theme.danger : theme.text2
            text: searchPage.controller.searchError ||
                  (searchPage.controller.searchBusy ? "正在搜索…" :
                   (searchPage.controller.searchPage === 0 ? "在顶部搜索框输入歌名、歌手或 UP 主。" :
                    (results.count === 0 ? "没有找到匹配的视频，换个关键词试试。" : "")))
            textFormat: Text.PlainText
            Layout.topMargin: 24
            Layout.leftMargin: 32
            Layout.rightMargin: 32
        }

        ListView {
            id: results
            objectName: "searchEntries"
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.topMargin: 12
            model: searchPage.controller.searchRows
            clip: true
            ScrollBar.vertical: MuseaScrollBar {}
            onModelChanged: positionViewAtBeginning()
            delegate: ItemDelegate {
                id: row
                required property var modelData
                x: 18
                width: results.width - 36
                height: 64
                leftPadding: 12
                rightPadding: 12
                enabled: !searchPage.controller.busy
                Accessible.name: "播放 " + modelData.title
                onClicked: searchPage.controller.playResult(modelData.bvid)
                background: Rectangle {
                    radius: 8
                    color: row.pressed ? theme.bgPressed : row.hovered || more.opened ? theme.bgHover : "transparent"
                    border.width: row.visualFocus ? 1 : 0
                    border.color: theme.accentDeep
                }
                contentItem: RowLayout {
                    spacing: 12
                    Rectangle {
                        Layout.preferredWidth: 80
                        Layout.preferredHeight: 45
                        radius: 7
                        color: theme.bgInset
                        LineIcon { anchors.centerIn: parent; name: "music"; color: theme.accentDeep }
                        Image {
                            anchors.fill: parent
                            source: row.modelData.cover || ""
                            sourceSize.width: 160
                            asynchronous: true
                            fillMode: Image.PreserveAspectCrop
                            opacity: status === Image.Ready ? 1 : 0
                            layer.enabled: opacity > 0
                            layer.effect: MultiEffect { maskEnabled: true; maskSource: coverMask }
                            Behavior on opacity { NumberAnimation { duration: 130 } }
                        }
                        Rectangle { id: coverMask; anchors.fill: parent; radius: 7; visible: false; layer.enabled: true }
                        Rectangle {
                            anchors.centerIn: parent
                            width: 27
                            height: 27
                            radius: width / 2
                            visible: row.hovered || row.visualFocus
                            color: Qt.alpha(theme.text1, 0.78)
                            LineIcon { anchors.centerIn: parent; name: "play"; color: "white"; width: 17; height: 17 }
                        }
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Label {
                            Layout.fillWidth: true
                            text: row.modelData.title
                            font.pixelSize: theme.body
                            elide: Text.ElideRight
                            color: theme.text1
                            textFormat: Text.PlainText
                            ToolTip.text: text
                            ToolTip.visible: row.hovered && truncated && !more.opened
                            ToolTip.delay: 500
                        }
                        Label {
                            Layout.fillWidth: true
                            text: row.modelData.author
                            font.pixelSize: theme.caption
                            elide: Text.ElideRight
                            color: theme.text2
                            textFormat: Text.PlainText
                        }
                    }
                    Label { text: row.modelData.duration; textFormat: Text.PlainText; color: theme.text2; font.pixelSize: theme.caption }
                    ToolButton {
                        id: actions
                        objectName: "searchRowActions"
                        Layout.preferredWidth: 34
                        Layout.preferredHeight: 34
                        padding: 0
                        Accessible.name: "搜索结果操作：" + row.modelData.title
                        ToolTip.visible: hovered && !more.opened
                        ToolTip.text: "更多操作"
                        ToolTip.delay: 500
                        contentItem: Item { LineIcon { anchors.centerIn: parent; name: "more"; color: theme.text2 } }
                        background: Rectangle {
                            radius: width / 2
                            color: actions.hovered || more.opened ? theme.bgHover : "transparent"
                            border.width: actions.visualFocus ? 1 : 0
                            border.color: theme.accentDeep
                        }
                        onClicked: more.open()
                        MuseaMenu {
                            id: more
                            x: actions.width - width
                            y: actions.height
                            MuseaMenuItem {
                                objectName: "searchInspectParts"
                                text: "查看选集"
                                onTriggered: searchPage.showParts(row.modelData.bvid, row.modelData.title, actions)
                            }
                            MuseaMenuItem {
                                objectName: "searchEnqueue"
                                text: "加入队列"
                                onTriggered: searchPage.controller.enqueueVideo(row.modelData.bvid)
                            }
                        }
                    }
                }
            }
        }

        RowLayout {
            Layout.alignment: Qt.AlignRight
            Layout.rightMargin: 32
            Layout.bottomMargin: 12
            Layout.fillWidth: true
            visible: searchPage.controller.searchPage > 0
            MuseaButton {
                text: "上一页"
                enabled: !searchPage.controller.searchBusy && searchPage.controller.searchPage > 1
                onClicked: searchPage.controller.searchOffset(-1)
            }
            Label { text: "第 " + searchPage.controller.searchPage + " 页"; color: theme.text2 }
            MuseaButton {
                text: "下一页"
                enabled: !searchPage.controller.searchBusy && searchPage.controller.searchHasMore
                onClicked: searchPage.controller.searchOffset(1)
            }
        }
    }
}
