import QtQuick
import QtQuick.Controls

Button {
    id: action
    property string emphasis: "secondary"
    Theme { id: theme }
    implicitHeight: 36
    horizontalPadding: 15
    font.pixelSize: 13
    font.weight: Font.Medium
    contentItem: Label {
        text: action.text
        font: action.font
        color: !action.enabled ? theme.text2 : action.emphasis === "danger" ? theme.dangerInk : action.emphasis === "primary" ? theme.accentInk : theme.text1
        opacity: action.enabled ? 1 : 0.64
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
    }
    background: Rectangle {
        radius: height / 2
        color: {
            if (!action.enabled) return theme.bgInset
            if (action.emphasis === "primary") return action.down || action.hovered ? theme.accentHover : theme.accent
            if (action.emphasis === "danger") return action.down || action.hovered ? "#f6d8d4" : "#fbe7e4"
            return action.down || action.hovered ? theme.bgHover : action.emphasis === "quiet" ? "transparent" : theme.bgInset
        }
        border.color: theme.accentDeep
        border.width: action.visualFocus ? 1 : 0
    }
}
