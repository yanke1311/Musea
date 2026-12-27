pragma Singleton
import QtQuick

QtObject {
    id: palette
    property bool reduceMotion: false
    property int skeletonCount: 0
    property real shimmer: 0
    property NumberAnimation wave: NumberAnimation {
        target: palette
        property: "shimmer"
        running: palette.skeletonCount > 0 && !palette.reduceMotion
        from: -0.25; to: 1.25
        duration: 1800
        loops: Animation.Infinite
    }
    property bool dark: false
    property string themeId: "mint"
    property color customAccent: "#10ce66"

    function luminance(color) {
        function linear(channel) {
            return channel <= 0.04045 ? channel / 12.92 : Math.pow((channel + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    }

    function foreground(color) {
        const lightness = luminance(color)
        return (lightness + 0.05) / 0.05 >= 1.05 / (lightness + 0.05) ? "#000000" : "#ffffff"
    }

    function mix(color, target, amount) {
        return Qt.rgba(color.r + (target - color.r) * amount,
                       color.g + (target - color.g) * amount,
                       color.b + (target - color.b) * amount, 1)
    }

    function readableDeep(color) {
        let result = color
        // Deep text remains readable on white and the softly tinted selected surface.
        for (let step = 0; step < 20 && luminance(result) > 0.12; ++step)
            result = mix(result, 0, 0.12)
        return result
    }

    readonly property var customColors: ({
        id: "custom", name: "自定义", accent: Qt.rgba(customAccent.r, customAccent.g, customAccent.b, 1),
        hover: mix(customAccent, 0, 0.13), ink: foreground(customAccent), deep: readableDeep(customAccent),
        soft: mix(customAccent, 1, 0.88), window: mix(customAccent, 1, 0.97), inset: mix(customAccent, 1, 0.94),
        heroLight: mix(customAccent, 1, 0.96), heroMid: mix(customAccent, 1, 0.83),
        heroDeep: mix(customAccent, 1, 0.48), stage: mix(customAccent, 1, 0.83), record: mix(customAccent, 0, 0.38)
    })
    property int cornerRadius: 18
    property int sidebarWidth: 240
    property int lyricOffsetMs: 0
    property int glassOpacity: 90
    property int fontScale: 100
    property bool compactDensity: false
    // accent 为饱和主色（CTA/进度），ink 为主色上的文字，deep 为浅底上的主色文字/图标，
    // soft 为选中软底，window/inset 为近中性表面，仅带极轻微色相。
    readonly property var themes: [
        { id: "mint", name: "薄荷", window: "#f4f6f5", inset: "#eef1ef", accent: "#10ce66", hover: "#0db45c", ink: "#ffffff", deep: "#0a9e50", soft: "#e2f6ea", heroLight: "#f3faf6", heroMid: "#d8f1e3", heroDeep: "#8fdfb8", stage: "#d9e9e5", record: "#618f83" },
        { id: "ocean", name: "海蓝", window: "#f3f6fa", inset: "#edf1f6", accent: "#2f7de0", hover: "#2668c4", ink: "#ffffff", deep: "#1f5fb0", soft: "#e0ecfa", heroLight: "#f2f7fd", heroMid: "#d9e9fa", heroDeep: "#93c0f2", stage: "#d8e6fa", record: "#587fae" },
        { id: "dusk", name: "暮紫", window: "#f6f4fa", inset: "#f0edf5", accent: "#8a5cf6", hover: "#7443e0", ink: "#ffffff", deep: "#6d3fd4", soft: "#ece4fb", heroLight: "#f8f4fd", heroMid: "#ebe0fa", heroDeep: "#c3a8f0", stage: "#e5dcf1", record: "#896ba7" },
        { id: "amber", name: "暖橙", window: "#faf6f1", inset: "#f4eee6", accent: "#f08a24", hover: "#d9761a", ink: "#ffffff", deep: "#c26a10", soft: "#fbeadb", heroLight: "#fff8ef", heroMid: "#fcead6", heroDeep: "#f5c489", stage: "#f0dfd0", record: "#ab7659" },
        { id: "red", name: "绯红", window: "#faf4f5", inset: "#f3ebed", accent: "#ef3e55", hover: "#d72e45", ink: "#ffffff", deep: "#bd263c", soft: "#fce3e8", heroLight: "#fff4f6", heroMid: "#f8dce3", heroDeep: "#ed9eae", stage: "#efdae0", record: "#a65e71" }
    ]
    readonly property var colors: {
        const preset = themeId === "custom" ? customColors : themes.find(option => option.id === themeId) || themes[0]
        if (dark) {
            const accent = Qt.color(preset.accent)
            return Object.assign({}, preset, {
                window: "#181a1d", inset: "#282c31", deep: mix(accent, 1, 0.51),
                soft: Qt.tint("#202328", Qt.alpha(accent, 0.2)),
                heroLight: "#24272b", heroMid: "#292c30", heroDeep: mix(accent, 0, 0.6),
                stage: Qt.tint("#191d20", Qt.alpha(accent, 0.17))
            })
        }
        if (themeId === "custom") return customColors
        return Object.assign({}, preset, { ink: foreground(Qt.color(preset.accent)), deep: readableDeep(Qt.color(preset.deep)) })
    }
}
