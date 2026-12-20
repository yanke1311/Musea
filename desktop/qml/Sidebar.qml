import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Effects

Item {
    id: side
    required property QtObject controller
    property bool updateAvailable: false
    property string page: "home"
    property int windowInset: 0
    signal navigate(string page)
    signal showSavePlaylist(Item source)
    signal showSettings(Item source)
    signal showAccount(Item source)

    Theme { id: theme }

    Rectangle {
        anchors.fill: parent
        anchors.margins: 6
        anchors.topMargin: side.windowInset ? side.windowInset + 4 : 6
        radius: theme.radiusLg
        color: theme.surfaceSoft
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.topMargin: 8 + side.windowInset
        anchors.bottomMargin: 12
        anchors.leftMargin: 16
        anchors.rightMargin: 16
        spacing: 6

        RowLayout {
            Layout.leftMargin: 7
            Layout.preferredHeight: 48
            Layout.bottomMargin: 6
            visible: side.height > 540
            spacing: 7
            Image {
                source: Qt.resolvedUrl(".").toString().startsWith("qrc:") ? "qrc:/musea/icons/musea.png" : "../icons/musea.png"
                Layout.preferredWidth: 36
                Layout.preferredHeight: 36
                sourceSize: Qt.size(96, 96)
                mipmap: true
            }
            Label {
                text: "Musea"
                font.family: Qt.platform.os === "windows" ? "Georgia" : "serif"
                font.pixelSize: 23
                font.weight: Font.Bold
                font.letterSpacing: -0.6
                color: theme.text1
            }
        }

        NavItem { labelText: "首页"; symbol: "home"; isActive: side.page === "home"; onClicked: side.navigate("home") }
        NavItem { labelText: "搜索"; symbol: "search"; isActive: side.page === "search"; onClicked: side.navigate("search") }

        Label {
            Layout.fillWidth: true
            Layout.topMargin: 16
            text: "我的音乐"
            color: theme.text2
            font.pixelSize: theme.caption
            font.weight: Font.Medium
            Layout.leftMargin: 12
            Layout.bottomMargin: 4
        }
        NavItem { labelText: "我喜欢的音乐"; symbol: "heart"; isActive: side.page === "favorites"; onClicked: side.navigate("favorites") }
        NavItem { labelText: "本地歌单"; symbol: "library"; isActive: side.page === "library"; onClicked: side.navigate("library") }

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 12
            Layout.topMargin: 16
            Label { text: "自建歌单"; font.pixelSize: theme.caption; font.weight: Font.Medium; color: theme.text2 }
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
                        radius: theme.radiusCover
                        gradient: Gradient {
                            orientation: Gradient.Vertical
                            GradientStop { position: 0; color: theme.hueFor(model.name).top }
                            GradientStop { position: 1; color: theme.hueFor(model.name).deep }
                        }
                        LineIcon { anchors.centerIn: parent; width: 15; height: 15; name: "music"; color: "#ffffff" }
                    }
                    Label {
                        Layout.fillWidth: true
                        text: model.name
                        elide: Text.ElideRight
                        color: theme.text1
                        font.pixelSize: theme.body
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

        RowLayout {
            objectName: "sidebarFooter"
            Layout.fillWidth: true
            Layout.topMargin: 12
            spacing: 6

            NavItem {
                id: settingsButton
                objectName: "sidebarSettings"
                labelText: "设置"
                symbol: "settings"
                Layout.preferredWidth: 84
                horizontalPadding: 8
                onClicked: side.showSettings(settingsButton)
                Rectangle {
                    visible: side.updateAvailable
                    anchors { top: parent.top; right: parent.right; margins: 5 }
                    width: 7
                    height: 7
                    radius: 4
                    color: theme.accentDeep
                }
            }

            ItemDelegate {
                id: accountButton
                objectName: "sidebarAccount"
                Layout.fillWidth: true
                Layout.preferredHeight: 40
                Layout.preferredWidth: 118
                horizontalPadding: 8
                verticalPadding: 0
                Accessible.name: "B 站账号：" + (side.controller.accountName || "未登录")
                onClicked: side.showAccount(accountButton)
                contentItem: RowLayout {
                    spacing: 6
                    Item {
                        Layout.preferredWidth: 26
                        Layout.preferredHeight: 26
                        Rectangle {
                            anchors.fill: parent
                            radius: 13
                            color: theme.accentSoft
                            visible: avatar.status !== Image.Ready
                            LineIcon {
                                anchors.centerIn: parent
                                width: 15
                                height: 15
                                name: "account"
                                color: theme.accentDeep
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
                            layer.effect: MultiEffect {
                                autoPaddingEnabled: false
                                maskEnabled: true
                                maskSource: avatarMask
                                // Keep fractional coverage at the rounded edge.
                                maskThresholdMin: 0.5
                                maskSpreadAtMin: 1
                            }
                        }
                        Rectangle { id: avatarMask; anchors.fill: parent; radius: 13; antialiasing: true; visible: false; layer.enabled: true }
                    }
                    Label {
                        Layout.fillWidth: true
                        text: side.controller.accountName || "未登录"
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        font.pixelSize: theme.body
                        color: theme.text1
                    }
                }
                ToolTip.visible: hovered
                ToolTip.text: side.controller.accountName ? ("B 站账号：" + side.controller.accountName) : "扫码登录 B 站并同步推荐与收藏"
                background: Rectangle {
                    color: parent.hovered ? theme.bgHover : "transparent"
                    radius: 8
                    border.width: parent.visualFocus ? 1 : 0
                    border.color: theme.accentDeep
                }
            }
        }
    }

}
