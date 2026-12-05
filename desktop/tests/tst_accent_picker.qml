import QtQuick
import QtQuick.Controls
import QtTest
import "../qml" as Musea

Item {
    id: window
    width: 1000; height: 760
    property string savedAccent: "#10ce66"
    property string savedTheme: "mint"
    Musea.AccentColorDialog {
        id: picker
        selectedColor: window.savedAccent
        onColorApplied: accent => { window.savedAccent = accent.toString(); window.savedTheme = "custom" }
    }
    QtObject { id: controller; property bool busy: false }
    Musea.TopBar {
        id: bar
        width: parent.width; height: 64
        controller: controller
        onRequestCustomAccent: source => picker.present(source)
    }
    TestCase {
        name: "SharedAccentPicker"
        when: windowShown
        function test_picker() {
            picker.present()
            tryCompare(picker, "opened", true)
            compare(picker.parent, Overlay.overlay)
            verify(Math.abs(picker.x - (picker.parent.width - picker.width) / 2) < 1)
            verify(Math.abs(picker.y - (picker.parent.height - picker.height) / 2) < 1)
            for (let i = 0; i < 12; ++i) verify(findChild(picker.contentItem, "accentPreset-" + i))
            mouseClick(findChild(picker.contentItem, "accentPreset-7"))
            compare(picker.draftColor.toString(), "#3b82f6")
            mouseClick(findChild(picker, "dialogSecondary"))
            tryCompare(picker, "visible", false)
            compare(window.savedAccent, "#10ce66")
            compare(window.savedTheme, "mint")
            picker.present()
            tryCompare(picker, "opened", true)
            compare(picker.draftColor.toString(), "#10ce66")
            mouseClick(findChild(picker.contentItem, "accentPreset-9"))
            mouseClick(findChild(picker, "dialogPrimary"))
            tryCompare(picker, "visible", false)
            compare(window.savedAccent, "#8a5cf6")
            compare(window.savedTheme, "custom")
            const quick = findChild(bar, "quickThemeButton")
            mouseClick(quick)
            const menu = findChild(bar, "quickThemeMenu")
            tryCompare(menu, "opened", true)
            const custom = findChild(menu, "quickThemeCustom")
            verify(custom)
            mouseClick(custom)
            tryCompare(picker, "opened", true)
            compare(picker.draftColor.toString(), "#8a5cf6")
            wait(200)
            verify(grabImage(picker.contentItem).width > 0)
            picker.reject()
        }
    }
}
