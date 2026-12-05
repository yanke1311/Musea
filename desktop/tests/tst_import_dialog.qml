import QtQuick
import QtQuick.Controls
import QtTest
import "../qml" as Musea

Item {
    width: 700
    height: 480

    QtObject {
        id: player
        property bool busy: false
        property var requests: []
        signal importFinished(bool ok, string error)
        function importLink(input) {
            requests.push(input)
            busy = true
            return true
        }
    }

    Button { id: openButton; text: "导入链接"; onClicked: dialog.present(openButton) }
    Musea.ImportDialog { id: dialog; controller: player }

    TestCase {
        name: "ImportDialog"
        when: windowShown

        function test_failureKeepsInputAndSuccessRestoresFocus() {
            const field = findChild(dialog, "importLinkField")
            const status = findChild(dialog, "importStatus")
            const submit = findChild(dialog, "dialogPrimary")
            mouseClick(openButton)
            tryCompare(dialog, "opened", true)
            tryCompare(field, "activeFocus", true)
            verify(submit.visible && !submit.enabled)
            keyClick(Qt.Key_Return)
            compare(player.requests, [])

            field.text = "  https://www.bilibili.com/video/BV1na4y1V7so?p=2  "
            keyClick(Qt.Key_Return)
            tryCompare(dialog, "working", true)
            compare(player.requests, ["https://www.bilibili.com/video/BV1na4y1V7so?p=2"])
            keyClick(Qt.Key_Return)
            keyClick(Qt.Key_Escape)
            compare(player.requests.length, 1)
            verify(dialog.opened)

            player.busy = false
            player.importFinished(false, "这个视频没有所选分 P")
            compare(status.text, "这个视频没有所选分 P")
            verify(field.invalid)
            verify(field.text.includes("?p=2"))
            verify(dialog.opened)

            field.text = "BV1na4y1V7so"
            verify(submit.enabled)
            mouseClick(submit)
            compare(player.requests.length, 2)
            player.busy = false
            player.importFinished(true, "")
            tryCompare(dialog, "opened", false)
            tryCompare(openButton, "activeFocus", true)
            verify(!openButton.visualFocus)
            compare(field.text, "")

            openButton.focus = false
            openButton.forceActiveFocus(Qt.TabFocusReason)
            tryCompare(openButton, "visualFocus", true)
            keyClick(Qt.Key_Space)
            tryCompare(dialog, "opened", true)
            compare(dialog.returnFocusReason, Qt.TabFocusReason)
            keyClick(Qt.Key_Escape)
            tryCompare(openButton, "activeFocus", true)
        }
    }
}
