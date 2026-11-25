import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

MuseaDialog {
    id: login
    required property QtObject controller
    readonly property bool signedIn: controller.accountName.length > 0
    readonly property bool canRefresh: !signedIn && ["idle", "waiting", "scanned", "expired", "error"].includes(controller.loginState)
    Theme { id: theme }
    title: "B 站账号"
    symbol: "account"
    preferredWidth: 368
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    primaryText: canRefresh ? "刷新二维码" : ""
    secondaryText: "关闭"
    onSubmitted: controller.beginLogin()
    onOpened: if (!controller.accountName && controller.loginState === "idle") controller.beginLogin()
    onClosed: controller.cancelLogin()

    Timer {
        interval: 1800
        repeat: true
        running: login.visible && (login.controller.loginState === "waiting" || login.controller.loginState === "scanned")
        onTriggered: login.controller.pollLogin()
    }
    Connections {
        target: login.controller
        function onAccountChanged() {
            if (login.visible && login.controller.accountName) login.close()
        }
        function onLoginChanged() {
            if (login.visible && !login.controller.accountName && login.controller.loginState === "idle")
                login.controller.beginLogin()
        }
    }
    contentItem: ColumnLayout {
        spacing: 12
        Rectangle {
            id: qrTile
            visible: !login.signedIn
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: 216
            Layout.preferredHeight: 216
            radius: 13
            color: theme.bgWindow
            border.color: theme.divider
            Image {
                anchors.fill: parent
                anchors.margins: 8
                source: login.visible ? login.controller.loginQr : ""
                visible: status === Image.Ready
                fillMode: Image.PreserveAspectFit
                cache: false
                smooth: false
                Accessible.name: "哔哩哔哩登录二维码"
            }
            BusyIndicator {
                anchors.centerIn: parent
                visible: running
                palette.dark: theme.accent
                running: login.visible && !login.signedIn && ["restoring", "generating", "committing"].includes(login.controller.loginState)
            }
            LineIcon {
                anchors.centerIn: parent
                visible: login.controller.loginQr.length === 0 && login.canRefresh
                width: 28
                height: 28
                name: "refresh"
                color: theme.accentDeep
            }
        }
        Label {
            Layout.fillWidth: true
            horizontalAlignment: login.signedIn ? Text.AlignLeft : Text.AlignHCenter
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: login.controller.loginError ? theme.dangerInk : theme.text2
            text: login.controller.loginError || (login.signedIn ? "当前账号 · " + login.controller.accountName
                : ({restoring: "正在恢复登录…", generating: "正在获取二维码…", waiting: "用哔哩哔哩 App 扫码并确认登录",
                    scanned: "已扫码，请在手机上确认", committing: "正在验证账号…", expired: "二维码已过期"})[login.controller.loginState]
                    || "扫码登录后可读取账号有权查看的字幕。")
        }
        MuseaButton {
            Layout.alignment: Qt.AlignLeft
            visible: login.signedIn
            text: "退出登录"
            emphasis: "danger"
            onClicked: login.controller.signOut()
        }
    }
}
