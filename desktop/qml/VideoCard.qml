import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ItemDelegate {
    id: card
    Theme { id: theme }
    property var cardData: ({})
    property bool playable: true

    Layout.fillWidth: true
    Layout.preferredWidth: 1
    Layout.preferredHeight: Math.round(width * 9 / 16) + 52
    clip: true
    Accessible.name: "查看选集：" + cardData.title
    padding: 0
    enabled: playable
    background: Rectangle { color: "transparent" }

    contentItem: ColumnLayout {
        spacing: 6

        Item {
            id: cover
            Layout.fillWidth: true
            Layout.preferredHeight: Math.round(width * 9 / 16)
            Rectangle {
                anchors.fill: parent
                radius: theme.radiusCover
                color: theme.bgInset
                clip: true
                Image {
                    anchors.fill: parent
                    source: card.cardData.cover || ""
                    sourceSize.width: 400
                    asynchronous: true
                    fillMode: Image.PreserveAspectCrop
                    opacity: status === Image.Ready ? 1 : 0
                    Behavior on opacity { NumberAnimation { duration: 150 } }
                }
                Label {
                    anchors.left: parent.left
                    anchors.bottom: parent.bottom
                    anchors.margins: 8
                    text: "选集  ›"
                    color: "white"
                    padding: 6
                    opacity: card.hovered || card.activeFocus ? 1 : 0
                    Behavior on opacity { NumberAnimation { duration: 140 } }
                    background: Rectangle { radius: height / 2; color: Qt.alpha(theme.text1, 0.75) }
                }
                Rectangle {
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    anchors.margins: 4
                    visible: card.cardData.duration && card.cardData.duration.length > 0
                    width: durationLabel.implicitWidth + 8
                    height: durationLabel.implicitHeight + 4
                    color: Qt.rgba(0, 0, 0, 0.55)
                    radius: 4
                    Label {
                        id: durationLabel
                        anchors.centerIn: parent
                        text: card.cardData.duration || ""
                        color: "white"
                        font.pixelSize: 11
                        font.family: theme.numericFont
                        font.weight: Font.Medium
                        font.letterSpacing: 0.3
                    }
                }
            }
        }

        Column {
            Layout.fillWidth: true
            spacing: 2
            Label {
                width: parent.width
                text: card.cardData.title || ""
                font.pixelSize: theme.body
                elide: Text.ElideRight
                color: theme.text1
            }
            Label {
                width: parent.width
                text: card.cardData.author || ""
                font.pixelSize: 12
                elide: Text.ElideRight
                color: theme.text2
            }
        }
    }
}
