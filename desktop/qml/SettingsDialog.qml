import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

MuseaDialog {
    id: dialog
    required property QtObject controller
    required property QtObject preferences
    property QtObject updates: null
    Theme { id: theme }
    preferredWidth: 460
    title: "设置"
    symbol: "settings"
    primaryText: "完成"
    onSubmitted: accept()

    component SettingChoice: ComboBox {
        id: choice
        Layout.preferredWidth: 131
        Layout.preferredHeight: 34
        padding: 0
        leftPadding: 11
        rightPadding: 30
        contentItem: Label {
            text: choice.displayText
            color: choice.enabled ? theme.text1 : theme.text2
            font.pixelSize: 13
            verticalAlignment: Text.AlignVCenter
        }
        indicator: LineIcon {
            name: "down"
            x: choice.width - width - 10
            y: (choice.height - height) / 2
            width: 15
            height: 15
            color: theme.text2
            rotation: choice.popup.visible ? 180 : 0
        }
        background: Rectangle {
            radius: 8
            color: choice.down ? theme.accentSoft : theme.bgWindow
            border.width: 1
            border.color: choice.visualFocus ? theme.accentDeep : theme.divider
        }
        delegate: ItemDelegate {
            id: option
            required property string modelData
            required property int index
            width: ListView.view.width
            height: 32
            leftPadding: 8
            text: modelData
            font.pixelSize: 13
            highlighted: choice.highlightedIndex === index
            background: Rectangle {
                radius: 6
                color: option.highlighted || option.hovered ? theme.bgHover : choice.currentIndex === option.index ? theme.accentSoft : "transparent"
            }
        }
        popup: Popup {
            width: choice.width
            y: choice.height + 4
            topMargin: 8
            bottomMargin: 8
            padding: 4
            contentItem: ListView {
                implicitHeight: contentHeight
                model: choice.delegateModel
                currentIndex: choice.highlightedIndex
                clip: true
            }
            background: Rectangle { radius: 9; color: theme.bgContent; border.color: theme.divider }
        }
    }

    component SettingSwitch: Switch {
        id: toggle
        Layout.preferredWidth: 46
        Layout.preferredHeight: 32
        padding: 0
        indicator: Rectangle {
            width: 44
            height: 24
            anchors.centerIn: parent
            radius: height / 2
            color: toggle.checked ? theme.accent : theme.bgInset
            border.width: 1
            border.color: toggle.visualFocus ? theme.accentDeep : theme.divider
            Rectangle {
                width: 17
                height: 17
                radius: width / 2
                x: 4 + (parent.width - width - 8) * toggle.visualPosition
                anchors.verticalCenter: parent.verticalCenter
                color: theme.bgContent
                border.color: theme.divider
            }
        }
    }

    contentItem: ColumnLayout {
        spacing: 9

        Label { text: "播放"; color: theme.accentDeep; font.weight: Font.DemiBold; font.pixelSize: theme.caption }
        RowLayout {
            Layout.fillWidth: true
            Label { text: "播放顺序"; Layout.fillWidth: true }
            SettingChoice {
                model: theme.playOrderNames
                currentIndex: dialog.controller.playOrder
                enabled: dialog.controller.canSetPlayOrder
                Accessible.name: "播放顺序"
                onActivated: index => dialog.controller.setPlayOrder(index)
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Label { text: "音量"; Layout.fillWidth: true }
            Slider {
                id: volume
                Layout.preferredWidth: 146
                Layout.preferredHeight: 32
                from: 0
                to: 1
                stepSize: 0.01
                value: dialog.controller.volume
                palette.dark: theme.accent
                palette.midlight: theme.bgInset
                handle: Rectangle {
                    width: 15
                    height: 15
                    radius: width / 2
                    x: volume.leftPadding + (volume.availableWidth - width) * volume.visualPosition
                    y: (volume.height - height) / 2
                    color: theme.bgContent
                    border.color: theme.accentDeep
                    border.width: volume.visualFocus ? 2 : 1
                }
                Accessible.name: "播放音量"
                onMoved: dialog.controller.setVolume(value)
            }
            Label {
                Layout.preferredWidth: 40
                horizontalAlignment: Text.AlignRight
                text: Math.round(dialog.controller.volume * 100) + "%"
                color: theme.text2
            }
        }
        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; Layout.topMargin: 5; Layout.bottomMargin: 5; color: theme.divider }
        Label { text: "外观"; color: theme.accentDeep; font.weight: Font.DemiBold; font.pixelSize: theme.caption }
        RowLayout {
            Layout.fillWidth: true
            Label { text: "主题"; Layout.fillWidth: true }
            Repeater {
                objectName: "themeOptions"
                model: ThemePalette.themes
                delegate: Button {
                    id: swatch
                    required property var modelData
                    objectName: "themeOption-" + modelData.id
                    Layout.preferredHeight: 34
                    horizontalPadding: 9
                    checkable: true
                    autoExclusive: true
                    checked: dialog.preferences.themeId === modelData.id
                    text: modelData.name
                    Accessible.name: modelData.name + "主题"
                    onClicked: dialog.preferences.themeId = modelData.id
                    contentItem: RowLayout {
                        spacing: 5
                        Rectangle {
                            Layout.preferredWidth: 11
                            Layout.preferredHeight: 11
                            radius: width / 2
                            color: swatch.modelData.accent
                            border.color: swatch.modelData.ink
                        }
                        Label { text: swatch.text; font.pixelSize: theme.caption; color: theme.text1 }
                    }
                    background: Rectangle {
                        radius: 8
                        color: swatch.checked ? theme.accentSoft : swatch.hovered ? theme.bgHover : theme.bgContent
                        border.color: swatch.checked || swatch.visualFocus ? theme.accentDeep : theme.divider
                    }
                }
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Label { text: "显示沉浸页歌词"; Layout.fillWidth: true }
            SettingSwitch {
                checked: dialog.preferences.lyricsVisible
                Accessible.name: "显示沉浸页歌词"
                onToggled: dialog.preferences.lyricsVisible = checked
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Label { text: "歌词字号"; Layout.fillWidth: true }
            SettingChoice {
                model: ["较小", "标准", "较大"]
                currentIndex: dialog.preferences.lyricSizeIndex
                Accessible.name: "歌词字号"
                onActivated: index => dialog.preferences.lyricSizeIndex = index
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Label { text: "减少动效"; Layout.fillWidth: true }
            SettingSwitch {
                checked: dialog.preferences.reduceMotion
                Accessible.name: "减少动效"
                onToggled: dialog.preferences.reduceMotion = checked
            }
        }
        ColumnLayout {
            Layout.fillWidth: true
            visible: dialog.updates !== null
            spacing: 8
            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: theme.divider }
            RowLayout {
                Layout.fillWidth: true
                Label { text: "当前版本 " + Qt.application.version; Layout.fillWidth: true }
                MuseaButton {
                    objectName: "checkForUpdates"
                    text: dialog.updates?.checking ? "正在检查…" : "检查更新"
                    enabled: !!dialog.updates && !dialog.updates.checking
                    onClicked: dialog.updates.check()
                }
            }
            RowLayout {
                Layout.fillWidth: true
                visible: updateStatus.text.length > 0
                Label {
                    id: updateStatus
                    Layout.fillWidth: true
                    text: dialog.updates?.status ?? ""
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    color: theme.text2
                }
                MuseaButton {
                    objectName: "openUpdateRelease"
                    visible: (dialog.updates?.releaseUrl.toString() ?? "").length > 0
                    text: "打开下载页"
                    onClicked: Qt.openUrlExternally(dialog.updates.releaseUrl)
                }
            }
            Label {
                objectName: "updateReleaseNotes"
                Layout.fillWidth: true
                text: dialog.updates?.releaseNotes ?? ""
                visible: text.length > 0
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                maximumLineCount: 3
                elide: Text.ElideRight
                color: theme.text2
            }
        }
    }
}
