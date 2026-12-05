import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

MuseaDialog {
    id: dialog
    required property QtObject controller
    property string failure: ""
    Theme { id: theme }
    title: "导入 B 站链接"
    symbol: "link"
    preferredWidth: 452
    primaryText: "加入队列"
    secondaryText: "取消"
    primaryEnabled: linkField.text.trim().length > 0 && !linkField.inputMethodComposing && !controller.busy
    focusTarget: linkField
    onSubmitted: {
        if (!primaryEnabled || working) return
        failure = ""
        working = controller.importLink(linkField.text.trim())
    }
    onClosed: {
        linkField.clear()
        failure = ""
    }

    Connections {
        target: dialog.controller
        function onImportFinished(ok, error) {
            if (!dialog.working) return
            dialog.working = false
            if (ok) dialog.accept()
            else {
                dialog.failure = error
                linkField.forceActiveFocus(Qt.TabFocusReason)
            }
        }
    }

    contentItem: ColumnLayout {
        spacing: 9
        Label {
            Layout.fillWidth: true
            text: "粘贴视频链接或输入 BV 号，将这段视频加入播放队列。"
            color: theme.text2
            wrapMode: Text.Wrap
            Layout.bottomMargin: 4
        }
        MuseaField {
            id: linkField
            objectName: "importLinkField"
            Layout.fillWidth: true
            implicitHeight: 46
            rightPadding: pasteAction.width + 16
            placeholderText: "B 站视频链接或 BV 号"
            Accessible.name: placeholderText
            readOnly: dialog.working
            invalid: dialog.failure.length > 0
            onTextEdited: dialog.failure = ""
            onAccepted: dialog.submitted()
            MuseaButton {
                id: pasteAction
                anchors.right: parent.right
                anchors.rightMargin: 7
                anchors.verticalCenter: parent.verticalCenter
                height: 30
                horizontalPadding: 11
                text: "粘贴"
                enabled: !dialog.working && linkField.canPaste
                Accessible.name: "粘贴视频链接"
                onClicked: {
                    linkField.forceActiveFocus(Qt.TabFocusReason)
                    linkField.selectAll()
                    linkField.paste()
                    dialog.failure = ""
                }
            }
        }
        Label {
            objectName: "importStatus"
            Layout.fillWidth: true
            text: dialog.working ? "正在读取视频信息…" : dialog.failure || "默认导入第一段。链接带 ?p=2 时导入第 2 段。"
            textFormat: Text.PlainText
            font.pixelSize: theme.caption
            color: dialog.failure ? theme.dangerInk : theme.text2
            wrapMode: Text.Wrap
        }
    }
}
