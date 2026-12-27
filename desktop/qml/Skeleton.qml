import QtQuick

Rectangle {
    id: block
    property bool shown: false
    radius: 5
    color: ThemePalette.dark ? "#2c3035" : "#f5f5f5"
    clip: true
    opacity: shown ? 1 : 0
    Behavior on opacity { enabled: !ThemePalette.reduceMotion; NumberAnimation {duration: 180} }
    Timer { interval: 150; running: block.visible && !block.shown; onTriggered: block.shown = true }
    onVisibleChanged: if (!visible) shown = false
    onShownChanged: ThemePalette.skeletonCount += shown ? 1 : -1
    Component.onDestruction: if (shown) ThemePalette.skeletonCount--

    // 所有可见占位共用一个时钟，按窗口横坐标对齐高光。
    Rectangle {
        visible: block.shown && !ThemePalette.reduceMotion
        readonly property real span: block.Window.window?.width || 1000
        width: span * 0.32
        height: block.height + width
        y: -width / 2
        x: visible ? ThemePalette.shimmer * span - block.mapToItem(null,0,0).x - width / 2 : 0
        rotation: 12
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop {position: 0; color: "#00ffffff"}
            GradientStop {position: 0.5; color: ThemePalette.dark ? "#0dffffff" : "#b0ffffff"}
            GradientStop {position: 1; color: "#00ffffff"}
        }
    }
}
