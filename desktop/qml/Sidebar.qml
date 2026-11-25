import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Effects

Item {
    id: side
    required property QtObject controller
    property string page: "home"
    property int windowInset: 0
    signal navigate(string page)
    signal showSavePlaylist(Item source)
    signal showSettings(Item source)
    signal showAccount(Item source)

    Theme { id: theme }

    Rectangle {
        anchors.fill: parent
        color: theme.bgWindow
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.topMargin: 8 + side.windowInset
        anchors.bottomMargin: 12
        anchors.leftMargin: 16
        anchors.rightMargin: 16
        spacing: 6

        // 用户卡片（访客态）
        ItemDelegate {
            id: accountButton
            Layout.fillWidth: true
            Layout.preferredHeight: 64
            Accessible.name: "B 站账号：" + (side.controller.accountName || "未登录")
            onClicked: side.showAccount(accountButton)
            contentItem: RowLayout {
                spacing: 10
                Item {
                    Layout.preferredWidth: 40
                    Layout.preferredHeight: 40
                    Rectangle {
                        anchors.fill: parent
                        radius: 20
                        color: theme.accentSoft
                        LineIcon {
                            anchors.centerIn: parent
                            width: 21
                            height: 21
                            name: "account"
                            color: theme.accentDeep
                            visible: avatar.status !== Image.Ready
                        }
                    }
                    Image {
                        id: avatar
                        anchors.fill: parent
                        source: side.controller.accountAvatar || ""
                        sourceSize.width: 80
                        asynchronous: true
                        fillMode: Image.PreserveAspectCrop
                        visible: status === Image.Ready
                        layer.enabled: status === Image.Ready
                        layer.effect: MultiEffect { maskEnabled: true; maskSource: avatarMask }
                    }
                    Rectangle { id: avatarMask; anchors.fill: parent; radius: 20; visible: false; layer.enabled: true }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 1
                    Label {
                        Layout.fillWidth: true
                        text: side.controller.accountName || "未登录"
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        font.pixelSize: theme.body
                        font.weight: Font.Medium
                        color: theme.text1
                    }
                    Label {
                        Layout.fillWidth: true
                        text: side.controller.accountName ? "B 站已连接" : "扫码同步推荐与收藏"
                        font.pixelSize: 11
                        color: theme.text2
                        elide: Text.ElideRight
                    }
                }
                LineIcon { name: "forward"; width: 15; height: 15; color: theme.text3 }
            }
            background: Rectangle {
                color: parent.hovered ? theme.bgHover : "transparent"
                radius: 8
                border.width: parent.visualFocus ? 1 : 0
                border.color: theme.accentDeep
            }
        }

        Item { Layout.preferredHeight: 8 }

        NavItem { labelText: "首页"; symbol: "home"; isActive: side.page === "home"; onClicked: side.navigate("home") }
        NavItem { labelText: "搜索"; symbol: "search"; isActive: side.page === "search"; onClicked: side.navigate("search") }

        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: theme.divider; Layout.topMargin: 12; Layout.bottomMargin: 10 }

        Label {
            Layout.fillWidth: true
            text: "我的音乐"
            color: theme.text2
            font.pixelSize: theme.caption
            Layout.leftMargin: 12
            Layout.bottomMargin: 4
        }
        NavItem { labelText: "本地歌单"; symbol: "library"; isActive: side.page === "library"; onClicked: side.navigate("library") }

        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: theme.divider; Layout.topMargin: 16; Layout.bottomMargin: 10 }

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 12
            Label { text: "自建歌单"; font.pixelSize: theme.body; font.weight: Font.DemiBold; color: theme.text1 }
            Item { Layout.fillWidth: true }
            Button {
                id: savePlaylistButton
                Layout.preferredWidth: 32
                Layout.preferredHeight: 32
                padding: 0
                onClicked: side.showSavePlaylist(savePlaylistButton)
                Accessible.name: "保存队列为歌单"
                ToolTip.visible: hovered
                ToolTip.text: "保存队列为歌单"
                contentItem: Item {
                    LineIcon { anchors.centerIn: parent; width: 16; height: 16; name: "plus"; color: theme.text2 }
                }
                background: Rectangle {
                    radius: 16
                    color: savePlaylistButton.hovered ? theme.bgHover : "transparent"
                    border.width: savePlaylistButton.visualFocus ? 1 : 0
                    border.color: theme.accentDeep
                }
            }
        }

        ListView {
            id: playlistList
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.topMargin: 4
            clip: true
            model: side.controller.playlists
            delegate: ItemDelegate {
                width: playlistList.width
                height: 48
                onClicked: side.controller.loadList(index)
                contentItem: RowLayout {
                    spacing: 10
                    Rectangle {
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 32
                        radius: 6
                        gradient: Gradient {
                            orientation: Gradient.Vertical
                            GradientStop { position: 0; color: Qt.lighter(theme.accent, 1.25) }
                            GradientStop { position: 1; color: theme.accent }
                        }
                        LineIcon { anchors.centerIn: parent; width: 16; height: 16; name: "music"; color: theme.accentInk }
                    }
                    Label {
                        Layout.fillWidth: true
                        text: model.name
                        elide: Text.ElideRight
                        color: theme.text1
                        font.pixelSize: 13
                    }
                    Label {
                        text: model.count
                        color: theme.text3
                        font.pixelSize: 11
                        font.family: theme.numericFont
                        font.weight: Font.Medium
                    }
                }
                background: Rectangle { color: parent.hovered ? theme.bgHover : "transparent"; radius: 8 }
            }
            Label {
                anchors.top: parent.top
                anchors.left: parent.left
                anchors.margins: 12
                visible: playlistList.count === 0
                text: "用 + 将队列保存为歌单"
                color: theme.text2
                font.pixelSize: theme.caption
            }
        }

        NavItem {
            id: settingsButton
            labelText: "设置"
            symbol: "settings"
            Layout.topMargin: 12
            onClicked: side.showSettings(settingsButton)
        }
    }

}
