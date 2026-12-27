import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Layouts

Item {
    id: row
    required property var comment
    property bool expanded: false
    property bool canOpenReplies: true
    property bool quoted: false
    signal toggleExpanded()
    signal openReplies()
    Theme { id: theme }
    readonly property color ink: theme.text1
    readonly property color muted: theme.text2
    implicitHeight: Math.max(avatar.height, details.implicitHeight) + 28

    Rectangle {
        anchors.fill: parent
        visible: row.quoted
        radius: 10
        color: theme.bgInset
    }

    Rectangle {
        id: avatar
        x: row.quoted ? 10 : 0
        y: 14
        width: 32
        height: 32
        radius: width / 2
        color: theme.bgInset
        Label {
            anchors.centerIn: parent
            text: Array.from(row.comment.author || "")[0] || "?"
            textFormat: Text.PlainText
            color: row.muted
            font.pixelSize: 13
            font.weight: Font.DemiBold
            Accessible.ignored: true
        }
        Skeleton { anchors.fill: parent; radius: width/2; visible: portrait.status === Image.Loading }
        Image {
            id: portrait
            objectName: "commentPortrait"
            anchors.fill: parent
            source: row.comment.avatar || ""
            sourceSize.width: 88
            sourceSize.height: 88
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            visible: status === Image.Ready
            layer.enabled: visible
            layer.effect: MultiEffect { maskEnabled: true; maskSource: avatarMask }
            Accessible.ignored: true
        }
        Rectangle { id: avatarMask; anchors.fill: parent; radius: width / 2; visible: false; layer.enabled: portrait.visible }
    }

    ColumnLayout {
        id: details
        anchors.left: avatar.right
        anchors.leftMargin: 10
        anchors.right: parent.right
        anchors.rightMargin: row.quoted ? 10 : 3
        y: 14
        spacing: 6

        RowLayout {
            Layout.fillWidth: true
            spacing: 7
            Label {
                Layout.fillWidth: true
                text: row.comment.author
                textFormat: Text.PlainText
                elide: Text.ElideRight
                font.pixelSize: 13
                font.weight: Font.DemiBold
                color: row.ink
            }
            Label {
                visible: Boolean(row.comment.byUploader)
                text: "UP 主"
                color: theme.accentDeep
                font.pixelSize: 10
                font.weight: Font.DemiBold
                leftPadding: 5
                rightPadding: 5
                topPadding: 2
                bottomPadding: 2
                background: Rectangle { radius: 4; color: theme.accentSoft }
            }
            Label {
                visible: Boolean(row.comment.createdAt)
                text: visible ? Qt.formatDate(new Date(row.comment.createdAt * 1000), "yyyy/M/d") : ""
                font.pixelSize: 11
                font.family: theme.numericFont
                color: row.muted
            }
        }

        Text {
            id: body
            objectName: "commentBody"
            Layout.fillWidth: true
            text: row.comment.bodyMarkup || row.comment.text
            textFormat: row.comment.bodyMarkup ? Text.StyledText : Text.PlainText
            Accessible.name: row.comment.text
            wrapMode: Text.Wrap
            maximumLineCount: row.expanded ? 2147483647 : row.quoted ? 3 : 4
            elide: Text.ElideRight
            font.pixelSize: theme.body
            color: row.ink
            lineHeightMode: Text.FixedHeight
            lineHeight: 20
            renderType: Qt.platform.os === "osx" ? Text.NativeRendering : Text.QtRendering
        }
        ToolButton {
            visible: row.expanded || body.truncated
            text: row.expanded ? "收起正文" : "展开全文"
            padding: 0
            font.pixelSize: 12
            implicitHeight: 28
            contentItem: Label { text: parent.text; font.pixelSize: 12; color: theme.accentDeep; verticalAlignment: Text.AlignVCenter }
            background: Rectangle { radius: 5; color: parent.hovered ? theme.bgHover : "transparent"; border.width: parent.visualFocus ? 1 : 0; border.color: theme.accentDeep }
            onClicked: row.toggleExpanded()
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 2
            spacing: 6
            LineIcon { Layout.preferredWidth: 14; Layout.preferredHeight: 14; name: "heart"; color: row.muted }
            Label {
                text: String(row.comment.likes || 0)
                font.pixelSize: 12
                font.family: theme.numericFont
                font.weight: Font.Medium
                color: row.muted
                Accessible.name: text + " 个赞"
            }
            Item { Layout.fillWidth: true }
            ToolButton {
                id: replies
                visible: row.canOpenReplies && row.comment.replies > 0
                implicitHeight: 28
                horizontalPadding: 6
                text: row.comment.replies + " 条回复"
                Accessible.name: "查看 " + text
                contentItem: RowLayout {
                    spacing: 4
                    Label { text: replies.text; font.pixelSize: 12; font.family: theme.numericFont; font.weight: Font.Medium; color: row.muted }
                    LineIcon { Layout.preferredWidth: 12; Layout.preferredHeight: 12; name: "forward"; color: row.muted }
                }
                background: Rectangle { radius: 6; color: replies.hovered ? theme.bgHover : "transparent"; border.width: replies.visualFocus ? 1 : 0; border.color: theme.accentDeep }
                onClicked: row.openReplies()
            }
        }
    }

    Rectangle {
        anchors.left: details.left
        anchors.right: details.right
        anchors.bottom: parent.bottom
        height: 1
        color: theme.divider
        visible: !row.quoted
    }
}
