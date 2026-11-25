import QtQuick

Item {
    id: typography
    visible: false
    readonly property bool ready: chinese.status === FontLoader.Ready && japanese.status === FontLoader.Ready
    readonly property var installedFamilies: Qt.fontFamilies()

    function familyFor(text, language) {
        const japaneseText = /^(ai-)?ja(?:[-_]|$)/i.test(language || "")
            || /[\u3041-\u3096\u30A1-\u30FA\uFF66-\uFF9D]/.test(text)
        const system = Qt.platform.os === "osx" ? (japaneseText ? "Hiragino Sans" : "PingFang SC")
            : Qt.platform.os === "windows" ? (japaneseText ? "Yu Gothic UI" : "Microsoft YaHei UI") : ""
        if (installedFamilies.includes(system)) return system
        const preferred = japaneseText ? japanese : chinese
        return preferred.status === FontLoader.Ready ? preferred.name : Qt.application.font.family
    }

    FontLoader { id: chinese; source: "../fonts/SourceHanSansCN-VF.otf" }
    FontLoader { id: japanese; source: "../fonts/SourceHanSansJP-VF.otf" }
}
