import QtQuick
import QtQuick.Controls

Button {
    id: action
    property string emphasis: "secondary"
    property real fillProgress: -1
    Theme { id: theme }
    implicitHeight: 36
    horizontalPadding: 15
    font.pixelSize: Math.round(13 * theme.fontScale)
    font.weight: Font.Medium
    contentItem: Label {
        text: action.text
        font: action.font
        color: action.fillProgress >= 0 ? (action.fillProgress >= 0.65 ? theme.accentInk : theme.text1)
            : !action.enabled ? theme.text2 : action.emphasis === "danger" ? theme.dangerInk : action.emphasis === "primary" ? theme.accentInk : theme.text1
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
            return action.down || action.hovered ? theme.bgHover : action.emphasis === "quiet" ? "transparent" : theme.surfaceSoft
        }
        border.color: theme.accentDeep
        border.width: action.visualFocus ? 1 : 0
        gradient: action.fillProgress >= 0 ? progressGradient : null
        Gradient {
            id: progressGradient
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: theme.accent }
            GradientStop { position: Math.max(0, action.fillProgress - 0.001); color: theme.accent }
            GradientStop { position: Math.max(0.001, action.fillProgress); color: theme.bgInset }
            GradientStop { position: 1; color: theme.bgInset }
        }
    }
}
