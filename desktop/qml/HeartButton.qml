import QtQuick
import QtQuick.Controls

// 红心收藏按钮：marked 为已收藏（实心红心），未收藏为描边红心
//（ToolButton.checked 是 FINAL 属性，故用 marked 表达收藏态）
ToolButton {
    id: heart
    property bool marked: false
    property string description: marked ? "取消喜欢" : "喜欢"
    // 图标尺寸可调（播放条主操作比列表行大一号），按钮随图标自适应
    property int iconSize: 15
    implicitWidth: heart.iconSize + 13
    implicitHeight: heart.iconSize + 13
    padding: 0
    Accessible.name: description
    ToolTip.visible: hovered
    ToolTip.text: description
    scale: down ? 0.9 : hovered ? 1.08 : 1
    Behavior on scale { NumberAnimation { duration: 140; easing.type: Easing.OutBack } }
    contentItem: Item {
        LineIcon {
            anchors.centerIn: parent
            width: heart.iconSize
            height: heart.iconSize
            name: heart.marked ? "heartFill" : "heart"
            color: heart.marked ? theme.danger : heart.hovered ? theme.text1 : theme.text2
        }
    }
    background: Rectangle {
        radius: height / 2
        color: heart.hovered ? theme.bgHover : "transparent"
        border.width: heart.visualFocus ? 1 : 0
        border.color: theme.danger
    }
    Theme { id: theme }
}
