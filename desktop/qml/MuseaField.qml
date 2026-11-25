import QtQuick
import QtQuick.Controls

TextField {
    id: field
    property bool invalid: false
    Theme { id: theme }
    implicitWidth: 160
    implicitHeight: 41
    leftPadding: 12
    rightPadding: 12
    verticalAlignment: Text.AlignVCenter
    selectByMouse: true
    font.pixelSize: theme.body
    color: theme.text1
    placeholderTextColor: theme.text2
    selectionColor: theme.accent
    selectedTextColor: theme.text1
    background: Rectangle {
        radius: 10
        color: field.activeFocus ? theme.bgContent : theme.bgWindow
        border.width: 1
        border.color: field.invalid ? theme.dangerInk : field.activeFocus ? theme.accentDeep : theme.divider
    }
}
