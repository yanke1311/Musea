import QtQuick
import QtQuick.Controls

Menu {
    Theme { id: theme }
    padding: 5
    implicitWidth: 154
    background: Rectangle { radius: 10; color: theme.bgContent; border.color: theme.divider }
}
