import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Layouts

Item {
    id: favoritesPage
    required property QtObject controller
    Theme { id: theme }

    Rectangle { anchors.fill: parent; color: theme.bgContent }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 32
        anchors.topMargin: 18
        spacing: 16

        RowLayout {
            Layout.fillWidth: true
            Label { text: "我喜欢的音乐"; font.pixelSize: theme.title; font.weight: Font.DemiBold; color: theme.text1 }
            Label {
                text: favoritesPage.controller.favoriteRows.length + " 首"
                color: theme.text2
                font.pixelSize: theme.caption
                font.family: theme.numericFont
                font.weight: Font.Medium
                Layout.leftMargin: 4
            }
            Item { Layout.fillWidth: true }
            MuseaButton {
                text: "播放全部"
                enabled: favoritesPage.controller.favoriteRows.length > 0 && !favoritesPage.controller.busy
                onClicked: favoritesPage.controller.playAllFavorites()
            }
        }

        ListView {
            id: list
            objectName: "favoritesList"
            Layout.fillWidth: true
            Layout.fillHeight: true
            model: favoritesPage.controller.favoriteRows
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: MuseaScrollBar {}
            spacing: 4

            Label {
                anchors.centerIn: parent
                visible: list.count === 0
                text: "还没有喜欢的音乐。\n点击曲目旁的红心，把它收进来。"
                color: theme.text2
                font.pixelSize: theme.caption
                horizontalAlignment: Text.AlignHCenter
            }

            delegate: ItemDelegate {
                id: row
                required property var modelData
                required property int index
                readonly property bool current: favoritesPage.controller.currentBvid === row.modelData.bvid
                                                && favoritesPage.controller.currentCid === row.modelData.cid
                width: list.width
                height: 68
                padding: 5
                enabled: !favoritesPage.controller.busy
                onClicked: favoritesPage.controller.playFavorite(row.modelData.bvid, row.modelData.cid)
                Accessible.name: "播放 " + row.modelData.title
                background: Rectangle {
                    radius: theme.radiusCard
                    color: row.hovered || row.activeFocus ? theme.bgHover : "transparent"
                }
                contentItem: RowLayout {
                    spacing: 12
                    CoverArtwork {
                        Layout.preferredWidth: 56
                        Layout.preferredHeight: 56
                        source: row.modelData.cover || ""
                        color: theme.accentSoft
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 3
                        Label {
                            Layout.fillWidth: true
                            text: row.modelData.title
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            color: row.current ? theme.accentDeep : theme.text1
                            font.pixelSize: theme.body
                            font.weight: row.current ? Font.DemiBold : Font.Medium
                        }
                        Label {
                            Layout.fillWidth: true
                            text: row.modelData.artist
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            color: theme.text2
                            font.pixelSize: theme.caption
                        }
                    }
                    HeartButton {
                        visible: row.hovered || row.activeFocus || marked
                        marked: favoritesPage.controller.isFavorite(row.modelData.bvid, row.modelData.cid, favoritesPage.controller.favoriteIds, favoritesPage.controller.firstPartIds)
                        description: marked ? "取消喜欢这首歌" : "喜欢这首歌"
                        onClicked: favoritesPage.controller.toggleFavorite(row.modelData.bvid, row.modelData.cid, row.modelData.title, row.modelData.artist, row.modelData.cover)
                    }
                }
            }
        }
    }
}
