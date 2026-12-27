import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ItemDelegate {
    id: nav
    Theme { id: theme }
    property string labelText: ""
    required property string symbol
    property string provider: ""
    property bool isActive: false

    Layout.fillWidth: true
    Layout.preferredHeight: 40
    horizontalPadding: 12
    Accessible.name: labelText

    contentItem: RowLayout {
        spacing: 10
        Item {
            Layout.preferredWidth: 20
            Layout.preferredHeight: 20
            SourceBadge { anchors.centerIn: parent; provider: nav.provider; visible: !!nav.provider }
            LineIcon {
                visible: !nav.provider
                name: nav.symbol
                anchors.centerIn: parent
                width: 17
                height: 17
                color: nav.isActive ? theme.accentDeep : theme.text2
            }
        }
        Label {
            text: nav.labelText
            font.pixelSize: theme.body
            font.weight: nav.isActive ? Font.DemiBold : Font.Normal
            color: nav.isActive ? theme.accentDeep : theme.text1
            Layout.fillWidth: true
        }
    }
    background: Rectangle {
        radius: theme.radiusCover
        color: nav.down ? theme.bgPressed : nav.isActive ? theme.accentSoft : nav.hovered ? theme.bgHover : "transparent"
        border.width: nav.visualFocus ? 1 : 0
        border.color: theme.accentDeep
    }
}
