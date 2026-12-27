import QtQuick

// 设计 token：品牌绿单强调色，变化的颜色由 ThemePalette 提供。
QtObject {
    readonly property color bgWindow: ThemePalette.colors.window
    readonly property color bgContent: ThemePalette.dark ? "#202328" : "#ffffff"
    readonly property color bgInset: ThemePalette.colors.inset
    readonly property color bgHover: Qt.alpha(text1, 0.055)
    readonly property color bgPressed: Qt.alpha(text1, 0.09)
    readonly property color accent: ThemePalette.colors.accent
    readonly property color accentHover: ThemePalette.colors.hover
    // Solid theme-color actions consistently use white; plain/soft surfaces retain accentDeep.
    readonly property color accentInk: "#ffffff"
    readonly property color accentDeep: ThemePalette.colors.deep
    readonly property color accentSoft: ThemePalette.colors.soft
    readonly property color heroLight: ThemePalette.colors.heroLight
    readonly property color heroMid: ThemePalette.colors.heroMid
    readonly property color heroDeep: ThemePalette.colors.heroDeep
    readonly property color stageTop: ThemePalette.colors.stage
    readonly property color record: ThemePalette.colors.record
    readonly property color text1: ThemePalette.dark ? "#f1f4f3" : "#172420"
    readonly property color text2: ThemePalette.dark ? "#bcc8c5" : "#606d68"
    readonly property color text3: ThemePalette.dark ? "#9aa7a3" : "#88958f"
    readonly property color divider: ThemePalette.dark ? "#22ffffff" : Qt.rgba(0, 0, 0, 0.08)
    readonly property color danger: "#F04C4C"
    readonly property color dangerInk: ThemePalette.dark ? "#ff9991" : "#a3312a"
    readonly property int sidebarWidth: Math.max(180, Math.min(280, ThemePalette.sidebarWidth))
    readonly property int topbarHeight: 64
    readonly property int playerHeight: 84
    readonly property int shellInset: 0
    readonly property int radiusCard: Math.max(8, Math.min(28, ThemePalette.cornerRadius))
    readonly property int radiusCover: Math.round(radiusCard * 10 / 18)
    readonly property int radiusLg: radiusCard + 4
    readonly property real glassOpacity: Math.max(40, Math.min(96, ThemePalette.glassOpacity)) / 100
    readonly property bool compactDensity: ThemePalette.compactDensity
    // elevation：全站三档阴影（alpha / blur / 垂直位移），MultiEffect 统一取用，禁止各自拍参数
    readonly property var elevation1: ({ alpha: 0.10, blur: 0.30, offset: 3 })
    readonly property var elevation2: ({ alpha: 0.14, blur: 0.36, offset: 6 })
    readonly property var elevation3: ({ alpha: 0.18, blur: 0.45, offset: 8 })
    // 内容主色池：艺人卡/歌单缩略/听歌来信按名称稳定散列取色
    //（tint 为卡片浸染，top/deep 为头像或缩略图渐变），同一名称永远同一色
    readonly property var contentHues: [
        { tint: "#e9f4f3", top: "#35978f", deep: "#1e605c" },
        { tint: "#e8effa", top: "#3f86dd", deep: "#1f5db4" },
        { tint: "#fae9ee", top: "#d35a77", deep: "#a53a56" },
        { tint: "#f8f0e4", top: "#d0963c", deep: "#9c6a1d" },
        { tint: "#edeff4", top: "#64779a", deep: "#43536f" },
        { tint: "#eaf3ec", top: "#4f9e64", deep: "#2f6e42" },
        { tint: "#f7ebe7", top: "#bc6043", deep: "#8a3f28" },
        { tint: "#efeaf6", top: "#8a6fd1", deep: "#5d48a0" }
    ]
    function hueFor(name) {
        let hash = 0
        for (let i = 0; i < name.length; i++) hash = (hash * 31 + name.charCodeAt(i)) >>> 0
        const hue = contentHues[hash % contentHues.length]
        return ThemePalette.dark ? Object.assign({}, hue, {
            tint: Qt.tint(bgContent, Qt.alpha(Qt.color(hue.top), 0.19)),
            deep: ThemePalette.mix(Qt.color(hue.deep), 1, 0.57)
        }) : hue
    }
    readonly property color surfaceSoft: Qt.tint(bgContent, Qt.alpha(bgInset, 0.55))
    readonly property real fontScale: Math.max(85, Math.min(125, ThemePalette.fontScale)) / 100
    readonly property int body: Math.round(14 * fontScale)
    readonly property int caption: Math.round(12 * fontScale)
    readonly property int title: Math.round(20 * fontScale)
    readonly property int display: Math.round(30 * fontScale)
    // 数字/计时用几何无衬线（QQ 用 Gilroy Bold；macOS 以系统 Avenir Next 近似）
    readonly property string numericFont: Qt.platform.os === "osx" ? "Avenir Next" : Qt.platform.os === "windows" ? "Segoe UI" : Qt.application.font.family
    readonly property real leading: 1.45
    readonly property var playOrderNames: ["顺序播放", "列表循环", "单曲循环", "随机播放"]
    readonly property var playOrderIcons: ["order", "repeat", "repeatOne", "shuffle"]

    function subtitleKind(language) {
        return !language || language.startsWith("ai-") ? "AI" : "CC"
    }

    function formatTime(ms) {
        const seconds = Math.floor(Math.max(0, ms) / 1000)
        return Math.floor(seconds / 60) + ":" + String(seconds % 60).padStart(2, "0")
    }
}
