import QtQuick

// 设计 token：与 docs/ui-spec.md §2 对齐，变化的颜色由 ThemePalette 提供。
QtObject {
    readonly property color bgWindow: ThemePalette.colors.window
    readonly property color bgContent: "#ffffff"
    readonly property color bgInset: ThemePalette.colors.inset
    readonly property color bgHover: Qt.rgba(0, 0, 0, 0.06)
    readonly property color bgPressed: Qt.rgba(0, 0, 0, 0.10)
    readonly property color accent: ThemePalette.colors.accent
    readonly property color accentHover: ThemePalette.colors.hover
    readonly property color accentInk: ThemePalette.colors.ink
    readonly property color accentDeep: ThemePalette.colors.deep
    readonly property color accentSoft: ThemePalette.colors.soft
    readonly property color heroLight: ThemePalette.colors.heroLight
    readonly property color heroMid: ThemePalette.colors.heroMid
    readonly property color heroDeep: ThemePalette.colors.heroDeep
    readonly property color stageTop: ThemePalette.colors.stage
    readonly property color record: ThemePalette.colors.record
    readonly property color text1: "#1c201e"
    readonly property color text2: "#6e7673"
    readonly property color text3: "#b3bab6"
    readonly property color divider: Qt.rgba(0, 0, 0, 0.08)
    readonly property color danger: "#F04C4C"
    readonly property color dangerInk: "#a3312a"
    readonly property int sidebarWidth: 240
    readonly property int topbarHeight: 64
    readonly property int playerHeight: 84
    readonly property int shellInset: 0
    readonly property int radiusCard: 12
    readonly property int radiusCover: 8
    // 字号 hierarchy 借鉴 QQ 音乐：正文 13/400、区块标题 20/500、强调 600
    readonly property int body: 13
    readonly property int caption: 12
    readonly property int title: 20
    readonly property int display: 30
    // 数字/计时用几何无衬线（QQ 用 Gilroy Bold；macOS 以系统 Avenir Next 近似）
    readonly property string numericFont: Qt.platform.os === "osx" ? "Avenir Next" : Qt.platform.os === "windows" ? "Segoe UI" : Qt.application.font.family
    readonly property real leading: 1.45
    readonly property var playOrderNames: ["顺序播放", "列表循环", "单曲循环", "随机播放"]
    readonly property var playOrderIcons: ["order", "repeat", "repeatOne", "shuffle"]

    function formatTime(ms) {
        const seconds = Math.floor(Math.max(0, ms) / 1000)
        return Math.floor(seconds / 60) + ":" + String(seconds % 60).padStart(2, "0")
    }
}
