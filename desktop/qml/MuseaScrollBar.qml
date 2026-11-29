import QtQuick
import QtQuick.Controls

ScrollBar {
    id: bar
    Theme { id: theme }
    policy: ScrollBar.AsNeeded
    padding: 0
    background: Item {}
    contentItem: Rectangle {
        implicitWidth: 6
        implicitHeight: 6
        radius: 3
        color: bar.pressed ? theme.text2 : bar.hovered ? theme.text3 : Qt.alpha(theme.text2, 0.55)
        opacity: bar.size < 1 && (bar.active || bar.hovered || bar.pressed) ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 180 } }
    }
}