import QtQuick
import QtQuick.Controls

Menu {
    Theme { id: theme }
    padding: 5
    implicitWidth: 154
    background: Rectangle { radius: theme.radiusCard; color: theme.bgContent; border.color: theme.divider }
}
