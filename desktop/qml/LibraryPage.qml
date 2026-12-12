import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: library
    Theme { id: theme }
    required property QtObject controller
    signal showSavePlaylist(Item source)

    Rectangle { anchors.fill: parent; color: theme.bgContent }

    RowLayout {
        anchors.fill: parent
        anchors.margins: 32
        anchors.topMargin: 18
        spacing: 24

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 16

            Label {
                text: "播放队列"
                font.pixelSize: theme.title
                font.weight: Font.DemiBold
                color: theme.text1
            }

            QueueView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                controller: library.controller
            }
        }

        Pane {
            Layout.preferredWidth: 260
            Layout.fillHeight: true
            padding: 14
            background: Rectangle { radius: theme.radiusCard; color: theme.surfaceSoft }

            ColumnLayout {
                anchors.fill: parent
                spacing: 12

                Label {
                    text: "本地歌单"
                    font.pixelSize: theme.body + 2
                    font.weight: Font.DemiBold
                    color: theme.text1
                }

                MuseaButton {
                    id: savePlaylistButton
                    Layout.fillWidth: true
                    text: "保存队列为歌单"
                    onClicked: library.showSavePlaylist(savePlaylistButton)
                }

                ListView {
                    id: playlistView
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    model: library.controller.playlists
                    clip: true
                    spacing: 3
                    Label {
                        visible: playlistView.count === 0
                        width: parent.width
                        text: "保存当前队列后，歌单会出现在这里。"
                        color: theme.text2
                        font.pixelSize: theme.caption
                        wrapMode: Text.Wrap
                        topPadding: 8
                    }
                    delegate: ItemDelegate {
                        id: savedList
                        width: playlistView.width
                        height: 54
                        padding: 6
                        Accessible.name: "将歌单加入队列：" + model.name
                        onClicked: library.controller.loadList(index)
                        contentItem: RowLayout {
                            spacing: 8
                            Rectangle {
                                Layout.preferredWidth: 34
                                Layout.preferredHeight: 34
                                color: theme.accentSoft
                                radius: 8
                                LineIcon { anchors.centerIn: parent; name: "music"; color: theme.accentDeep }
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2
                                Label {
                                    Layout.fillWidth: true
                                    text: model.name
                                    font.pixelSize: theme.body
                                    color: theme.text1
                                    textFormat: Text.PlainText
                                    elide: Text.ElideRight
                                    font.weight: Font.Medium
                                }
                                Label { text: model.count + " 首"; color: theme.text2; font.pixelSize: theme.caption; font.family: theme.numericFont; font.weight: Font.Medium }
                            }
                            ToolButton {
                                id: playlistActions
                                Layout.preferredWidth: 32
                                Layout.preferredHeight: 32
                                padding: 0
                                Accessible.name: "歌单操作：" + model.name
                                contentItem: Item { LineIcon { anchors.centerIn: parent; name: "more"; color: theme.text2 } }
                                onClicked: savedMenu.open()
                                MuseaMenu {
                                    id: savedMenu
                                    x: playlistActions.width - width
                                    y: playlistActions.height
                                    MuseaMenuItem { text: "加入队列"; onTriggered: library.controller.loadList(index) }
                                    MuseaMenuItem {
                                        text: "删除歌单…"
                                        destructive: true
                                        onTriggered: {
                                            deleteDialog.playlistId = model.id
                                            deleteDialog.playlistName = model.name
                                            deleteDialog.present(playlistActions)
                                        }
                                    }
                                }
                            }
                        }
                        background: Rectangle {
                            radius: 10
                            color: savedList.hovered ? theme.bgContent : "transparent"
                            border.width: savedList.visualFocus ? 1 : 0
                            border.color: theme.accentDeep
                        }
                    }
                }
            }
        }
    }

    MuseaDialog {
        id: deleteDialog
        property var playlistId
        property string playlistName
        preferredWidth: 382
        title: "删除歌单？"
        primaryText: "删除歌单"
        secondaryText: "取消"
        destructive: true
        onSubmitted: accept()
        onAccepted: library.controller.deletePlaylist(playlistId)
        contentItem: Label {
            text: "将删除歌单「" + deleteDialog.playlistName + "」。"
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: theme.text2
        }
    }
}
