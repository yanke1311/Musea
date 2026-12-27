import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Window {
    id: floating
    title: "Musea 桌面歌词"
    required property string line
    required property string status
    required property LyricTypography typography
    property string subtitleLanguage: ""
    property bool motionEnabled: true
    property int lyricSize: 24
    Theme { id: theme }
    signal closeRequested()
    width: 650
    height: Math.max(78, Math.ceil(lyricSize * 2.8) + 20)
    flags: Qt.Window | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint
    transientParent: null
    color: "transparent"
    onClosing: floating.closeRequested()
    onMotionEnabledChanged: if (!motionEnabled) lineTransition.complete()
    onVisibleChanged: if (!visible) lineTransition.complete()

    Rectangle {
        anchors.fill: parent
        radius: theme.radiusCard
        border.color: Qt.alpha(theme.bgContent, 0.16)
        color: Qt.alpha(theme.text1, 0.9)
        DragHandler {
            target: null
            onActiveChanged: if (active) floating.startSystemMove()
        }
        RowLayout {
            anchors.fill: parent
            anchors.margins: 10
            spacing: 8
            Label {
                id: caption
                objectName: "floatingCaption"
                readonly property bool isLyric: text.length > 0 && text !== floating.status
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                text: floating.line || floating.status
                textFormat: Text.PlainText
                color: isLyric ? theme.accentSoft : Qt.alpha(theme.bgContent, 0.8)
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
                lineHeight: 1.3
                lineHeightMode: Text.ProportionalHeight
                renderType: Qt.platform.os === "osx" ? Text.NativeRendering : Text.QtRendering
                font.family: floating.typography.familyFor(text, isLyric ? floating.subtitleLanguage : "")
                font.pixelSize: isLyric ? floating.lyricSize : 14
                font.weight: isLyric ? Font.Bold : Font.Medium
                font.letterSpacing: 0.1
                font.contextFontMerging: true
                Behavior on text {
                    enabled: floating.visible && floating.motionEnabled
                    SequentialAnimation {
                        id: lineTransition
                        NumberAnimation { target: caption; property: "opacity"; to: 0; duration: 75; easing.type: Easing.InQuad }
                        PropertyAction {}
                        NumberAnimation { target: caption; property: "opacity"; to: 1; duration: 205; easing.type: Easing.OutQuad }
                    }
                }
            }
            ToolButton {
                Layout.preferredWidth: 34
                Layout.preferredHeight: 34
                Accessible.name: "关闭桌面歌词"
                contentItem: Item { LineIcon { anchors.centerIn: parent; name: "close"; color: theme.accentSoft } }
                background: Rectangle { radius: 17; color: parent.hovered || parent.visualFocus ? Qt.alpha(theme.bgContent, 0.16) : "transparent" }
                onClicked: floating.close()
            }
        }
    }
}
