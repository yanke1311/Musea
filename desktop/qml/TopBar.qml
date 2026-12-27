import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Window

Item {
    id: toolbarRoot
    required property QtObject controller
    property alias searchText: searchField.text
    property bool canGoBack: false
    property bool canGoForward: false
    property bool canRefresh: false
    signal refreshRequested()
    signal showAccount(Item source)
    signal showSettings(Item source)
    function focusSearch() { searchField.forceActiveFocus(); searchField.selectAll() }
    signal back()
    signal forward()
    signal importLink(Item source)
    signal search(string text)
    signal browseSearch()
    signal themeSelected(string themeId)
    signal requestCustomAccent(Item source)

    Theme { id: theme }

    // Behind the controls: only otherwise-unhandled empty toolbar space starts a native drag.
    MouseArea {
        anchors.fill: parent
        enabled: Qt.platform.os === "osx"
        acceptedButtons: Qt.LeftButton
        onPressed: mouse => {
            if (toolbarRoot.Window.window) toolbarRoot.Window.window.startSystemMove()
        }
    }

    component ToolbarButton: ToolButton {
        id: navButton
        required property string symbol
        required property string description
        property bool emphasized: false
        Layout.preferredWidth: 32
        Layout.preferredHeight: 32
        padding: 0
        Accessible.name: description
        ToolTip.visible: hovered
        ToolTip.text: description
        contentItem: Item {
            LineIcon {
                anchors.centerIn: parent
                width: 17
                height: 17
                name: navButton.symbol
                color: navButton.emphasized ? theme.accentDeep : navButton.enabled ? theme.text1 : theme.text3
            }
        }
        background: Rectangle {
            radius: 16
            color: navButton.emphasized ? theme.accentSoft : navButton.hovered ? theme.bgHover : "transparent"
            border.width: navButton.visualFocus ? 1 : 0
            border.color: theme.accentDeep
        }
    }

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: 32
        anchors.rightMargin: 32
        spacing: 8

        ToolbarButton { symbol: "back"; description: "后退"; enabled: toolbarRoot.canGoBack; onClicked: toolbarRoot.back() }
        ToolbarButton { symbol: "forward"; description: "前进"; enabled: toolbarRoot.canGoForward; onClicked: toolbarRoot.forward() }
        ToolbarButton {
            symbol: "refresh"
            description: "刷新音乐发现"
            enabled: toolbarRoot.canRefresh
            ToolTip.text: toolbarRoot.controller.discoveryError || description
            onClicked: toolbarRoot.refreshRequested()
        }

        TextField {
            id: searchField
            onActiveFocusChanged: if (activeFocus && enabled) toolbarRoot.browseSearch()
            Layout.preferredWidth: 360
            Layout.maximumWidth: 360
            Layout.fillWidth: true
            Layout.leftMargin: 6
            Layout.preferredHeight: 36
            padding: 10
            leftPadding: 39
            rightPadding: clearSearch.visible ? 33 : 12
            verticalAlignment: Text.AlignVCenter
            font.pixelSize: theme.body
            color: theme.text1
            enabled: (toolbarRoot.controller.activeAccounts ?? []).length > 0
            placeholderText: !enabled ? "登录平台后搜索音乐" : toolbarRoot.controller.biliActive ? "搜索歌曲、歌手或 UP 主" : "搜索歌曲或歌手"
            placeholderTextColor: theme.text2
            maximumLength: 100
            selectByMouse: true
            onAccepted: if (!inputMethodComposing && text.trim().length > 0) toolbarRoot.search(text.trim())
            background: Rectangle {
                radius: 18
                LineIcon {
                    anchors.left: parent.left
                    anchors.leftMargin: 13
                    anchors.verticalCenter: parent.verticalCenter
                    width: 15
                    height: 15
                    name: "search"
                    color: theme.text2
                }
                color: searchField.activeFocus ? theme.bgContent : theme.surfaceSoft
                border.color: searchField.activeFocus ? theme.accentDeep : theme.divider
                border.width: 1
            }
            ToolButton {
                id: clearSearch
                anchors.right: parent.right
                anchors.rightMargin: 4
                anchors.verticalCenter: parent.verticalCenter
                width: 28
                height: 28
                visible: searchField.text.length > 0
                padding: 0
                Accessible.name: "清空搜索框"
                contentItem: Item {
                    LineIcon { anchors.centerIn: parent; name: "close"; width: 15; height: 15; color: theme.text2 }
                }
                background: Rectangle {
                    radius: width / 2
                    color: clearSearch.hovered ? theme.bgHover : "transparent"
                    border.width: clearSearch.visualFocus ? 1 : 0
                    border.color: theme.accentDeep
                }
                onClicked: { searchField.clear(); searchField.forceActiveFocus() }
            }
        }

        Item { Layout.fillWidth: true }

        ToolbarButton {
            id: themeAction
            objectName: "quickThemeButton"
            symbol: "palette"
            description: "切换主题"
            Accessible.description: "当前主题为" + ThemePalette.colors.name
            emphasized: themeMenu.visible
            ToolTip.visible: hovered && !themeMenu.visible
            ToolTip.text: "主题 · " + ThemePalette.colors.name
            onClicked: themeMenu.open()

            MuseaMenu {
                id: themeMenu
                objectName: "quickThemeMenu"
                x: themeAction.width - width
                y: themeAction.height + 6
                onClosed: themeAction.forceActiveFocus()
                Instantiator {
                    model: ThemePalette.themes
                    delegate: MuseaMenuItem {
                        required property var modelData
                        text: modelData.name
                        swatch: modelData.accent
                        checkable: true
                        autoExclusive: true
                        checked: ThemePalette.colors.id === modelData.id
                        onTriggered: toolbarRoot.themeSelected(modelData.id)
                    }
                    onObjectAdded: (index, object) => themeMenu.insertItem(index, object)
                    onObjectRemoved: (index, object) => themeMenu.removeItem(object)
                }
                MuseaMenuItem {
                    objectName: "quickThemeCustom"
                    text: "自定义…"
                    swatch: ThemePalette.customAccent
                    checkable: true
                    checked: ThemePalette.themeId === "custom"
                    onTriggered: toolbarRoot.requestCustomAccent(themeAction)
                }
            }
        }

        MuseaButton {
            id: importAction
            visible: toolbarRoot.controller.biliActive === true
            text: "导入链接"
            enabled: searchField.enabled && !toolbarRoot.controller.busy
            onClicked: toolbarRoot.importLink(importAction)
        }
        ToolbarButton {
            id: settings
            symbol: "settings"
            description: "设置"
            onClicked: toolbarRoot.showSettings(settings)
        }
        ToolButton {
            id: account
            objectName: "platformAvatar"
            Accessible.name: "管理平台账号"
            Layout.preferredWidth: 56
            Layout.preferredHeight: 40
            padding: 0
            onClicked: toolbarRoot.showAccount(account)
            contentItem: RowLayout {
                spacing: 5
                AccountAvatar {
                    accounts: toolbarRoot.controller.activeAccounts ?? []
                    Layout.preferredWidth: 36
                    Layout.preferredHeight: 36
                }
                LineIcon { name: "down"; color: theme.text2; Layout.preferredWidth: 13; Layout.preferredHeight: 13 }
            }
            background: Rectangle { color: account.hovered ? theme.bgHover : "transparent"; radius: 18 }
        }
    }
}
