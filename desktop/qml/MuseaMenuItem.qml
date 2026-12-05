import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

MenuItem {
    id: action
    property bool destructive: false
    property color swatch: "transparent"
    Theme { id: theme }
    implicitHeight: 34
    leftPadding: 10
    rightPadding: 8
    contentItem: RowLayout {
        spacing: 7
        Rectangle {
            visible: action.swatch.a > 0
            Layout.preferredWidth: 11
            Layout.preferredHeight: 11
            radius: width / 2
            color: action.swatch
            border.color: theme.divider
        }
        Label {
            Layout.fillWidth: true
            text: action.text
            textFormat: Text.PlainText
            font.pixelSize: 13
            font.weight: action.checked ? Font.Medium : Font.Normal
            color: !action.enabled ? theme.text2 : action.destructive ? theme.dangerInk : action.checked ? theme.accentDeep : theme.text1
        }
        LineIcon {
            visible: action.checkable
            opacity: action.checked ? 1 : 0
            Layout.preferredWidth: 15
            Layout.preferredHeight: 15
            name: "check"
            color: theme.accentDeep
        }
    }
    indicator: null
    background: Rectangle {
        radius: 6
        color: action.pressed ? theme.bgPressed : action.highlighted || action.hovered ? theme.bgHover : action.checked ? theme.accentSoft : "transparent"
    }
}
