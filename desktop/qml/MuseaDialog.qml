import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Dialog {
    id: shell
    property int preferredWidth: 420
    property string symbol: ""
    property string primaryText: ""
    property string secondaryText: ""
    property bool primaryEnabled: true
    property bool destructive: false
    property bool working: false
    property Item focusTarget: null
    property Item returnFocus: null
    property int returnFocusReason: Qt.OtherFocusReason
    /// 标题栏上下留白可按弹窗单独配置；默认值保持其他弹窗现有外观。
    property int headerTopPadding: 17
    property int headerBottomPadding: 0
    signal submitted()
    Theme { id: theme }

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: parent ? Math.min(preferredWidth, parent.width - 32) : preferredWidth
    modal: true
    focus: true
    closePolicy: working ? Popup.NoAutoClose : Popup.CloseOnEscape
    padding: 22
    spacing: 0

    function present(source) {
        returnFocus = source || parent?.Window.window?.activeFocusItem || null
        returnFocusReason = returnFocus?.visualFocus ? Qt.TabFocusReason : Qt.OtherFocusReason
        open()
    }

    onOpened: (focusTarget || (secondary.visible ? secondary : closeButton)).forceActiveFocus(Qt.TabFocusReason)
    onClosed: {
        if (returnFocus && returnFocus.enabled && returnFocus.visible) returnFocus.forceActiveFocus(returnFocusReason)
        returnFocus = null
    }

    Overlay.modal: Rectangle { color: Qt.alpha(theme.text1, 0.25) }
    background: Rectangle { radius: 16; color: theme.bgContent; border.color: theme.divider }

    header: Item {
        // 按内容高度加上下留白计算，字体变大时不会裁切标题与关闭按钮。
        implicitHeight: titleRow.implicitHeight + shell.headerTopPadding + shell.headerBottomPadding
        RowLayout {
            id: titleRow
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: 22
            anchors.rightMargin: 16
            anchors.topMargin: shell.headerTopPadding
            spacing: 10
            Rectangle {
                visible: shell.symbol.length > 0
                Layout.preferredWidth: 32
                Layout.preferredHeight: 32
                radius: 10
                color: theme.accentSoft
                LineIcon { anchors.centerIn: parent; name: shell.symbol; width: 18; height: 18; color: theme.accentDeep }
            }
            Label {
                Layout.fillWidth: true
                text: shell.title
                textFormat: Text.PlainText
                elide: Text.ElideRight
                font.pixelSize: 20
                font.weight: Font.DemiBold
                color: theme.text1
            }
            ToolButton {
                id: closeButton
                Layout.preferredWidth: 32
                Layout.preferredHeight: 32
                padding: 0
                enabled: !shell.working
                Accessible.name: "关闭" + shell.title
                contentItem: Item {
                    LineIcon { anchors.centerIn: parent; name: "close"; width: 17; height: 17; color: theme.text2; opacity: closeButton.enabled ? 1 : 0.5 }
                }
                background: Rectangle {
                    radius: width / 2
                    color: closeButton.hovered ? theme.bgHover : "transparent"
                    border.width: closeButton.visualFocus ? 1 : 0
                    border.color: theme.accentDeep
                }
                onClicked: shell.reject()
            }
        }
    }

    footer: Item {
        visible: shell.primaryText.length > 0 || shell.secondaryText.length > 0
        implicitHeight: visible ? actions.implicitHeight + 20 : 0
        RowLayout {
            id: actions
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: 22
            anchors.rightMargin: 22
            spacing: 8
            Item { Layout.fillWidth: true }
            MuseaButton {
                id: secondary
                objectName: "dialogSecondary"
                visible: shell.secondaryText.length > 0
                enabled: !shell.working
                text: shell.secondaryText
                onClicked: shell.reject()
            }
            MuseaButton {
                objectName: "dialogPrimary"
                visible: shell.primaryText.length > 0
                enabled: shell.primaryEnabled && !shell.working
                text: shell.primaryText
                emphasis: shell.destructive ? "danger" : "primary"
                onClicked: shell.submitted()
            }
        }
    }
}
