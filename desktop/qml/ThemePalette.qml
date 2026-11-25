pragma Singleton
import QtQuick

QtObject {
    property string themeId: "mint"
    // accent 为饱和主色（CTA/进度），ink 为主色上的文字，deep 为浅底上的主色文字/图标，
    // soft 为选中软底，window/inset 为近中性表面，仅带极轻微色相。
    readonly property var themes: [
        { id: "mint", name: "薄荷", window: "#f4f6f5", inset: "#eef1ef", accent: "#10ce66", hover: "#0db45c", ink: "#ffffff", deep: "#0a9e50", soft: "#e2f6ea", heroLight: "#f3faf6", heroMid: "#d8f1e3", heroDeep: "#8fdfb8", stage: "#d9e9e5", record: "#618f83" },
        { id: "ocean", name: "海蓝", window: "#f3f6fa", inset: "#edf1f6", accent: "#2f7de0", hover: "#2668c4", ink: "#ffffff", deep: "#1f5fb0", soft: "#e0ecfa", heroLight: "#f2f7fd", heroMid: "#d9e9fa", heroDeep: "#93c0f2", stage: "#d8e6fa", record: "#587fae" },
        { id: "dusk", name: "暮紫", window: "#f6f4fa", inset: "#f0edf5", accent: "#8a5cf6", hover: "#7443e0", ink: "#ffffff", deep: "#6d3fd4", soft: "#ece4fb", heroLight: "#f8f4fd", heroMid: "#ebe0fa", heroDeep: "#c3a8f0", stage: "#e5dcf1", record: "#896ba7" },
        { id: "amber", name: "暖橙", window: "#faf6f1", inset: "#f4eee6", accent: "#f08a24", hover: "#d9761a", ink: "#ffffff", deep: "#c26a10", soft: "#fbeadb", heroLight: "#fff8ef", heroMid: "#fcead6", heroDeep: "#f5c489", stage: "#f0dfd0", record: "#ab7659" }
    ]
    readonly property var colors: themes.find(option => option.id === themeId) || themes[0]
}