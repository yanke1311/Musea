import QtQuick
import QtTest
import "../qml" as Musea

TestCase {
    name: "ThemePaletteContrast"

    function contrast(first, second) {
        const a = Musea.ThemePalette.luminance(Qt.color(first))
        const b = Musea.ThemePalette.luminance(Qt.color(second))
        return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)
    }

    function cleanup() {
        Musea.ThemePalette.themeId = "mint"
        Musea.ThemePalette.customAccent = "#10ce66"
    }

    function test_presets() {
        compare(Musea.ThemePalette.themes.length, 5)
        for (const preset of Musea.ThemePalette.themes) {
            Musea.ThemePalette.themeId = preset.id
            const colors = Musea.ThemePalette.colors
            compare(colors.id, preset.id)
            verify(contrast(colors.accent, colors.ink) >= 4.5, preset.id + " foreground")
            verify(contrast(colors.deep, colors.soft) >= 4.5, preset.id + " deep")
        }
    }

    function test_custom_data() {
        return ["#000000", "#ffffff", "#ffff00", "#00ffff", "#ff00ff", "#0000ff", "#ff0000", "#777777", "#10ce66"].map(color => ({tag: color, color: color}))
    }

    function test_custom(data) {
        Musea.ThemePalette.themeId = "custom"
        Musea.ThemePalette.customAccent = data.color
        const colors = Musea.ThemePalette.colors
        compare(colors.id, "custom")
        compare(colors.accent, Qt.color(data.color))
        verify(contrast(colors.accent, colors.ink) >= 4.5, "accent foreground")
        verify(contrast(colors.deep, colors.soft) >= 4.5, "deep foreground on soft")
        verify(contrast(colors.deep, "#ffffff") >= 4.5, "deep foreground on white")
        for (const key of ["hover", "soft", "window", "inset", "heroLight", "heroMid", "heroDeep", "stage", "record"])
            verify(Qt.isQtObject(colors[key]) || Qt.color(colors[key]).a === 1, key + " opaque")
    }

    function test_unknownThemeFallsBack() {
        Musea.ThemePalette.themeId = "unknown"
        compare(Musea.ThemePalette.colors.id, "mint")
    }
}
