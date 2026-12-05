pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

MuseaDialog {
    id: picker
    objectName: "customAccentPicker"
    property color selectedColor: "#10ce66"
    property real hue: 0.4
    property real saturation: 0.9
    property real brightness: 0.8
    readonly property color draftColor: Qt.hsva(hue, saturation, brightness, 1)
    readonly property var presets: ["#ef4444", "#f97316", "#fbbf24", "#84cc16", "#10ce66", "#14b8a6", "#06b6d4", "#3b82f6", "#6366f1", "#8a5cf6", "#d946ef", "#ec4899"]
    signal colorApplied(color accent)
    Theme { id: theme }
    title: "主题颜色自定义"
    symbol: "palette"
    preferredWidth: 448
    primaryText: "立即使用"
    secondaryText: "取消"
    focusTarget: presetGrid
    onAboutToShow: setDraft(selectedColor)
    onSubmitted: { colorApplied(draftColor); accept() }

    function setDraft(value) {
        const color = Qt.color(value)
        if (color.hsvHue >= 0) hue = color.hsvHue
        saturation = color.hsvSaturation
        brightness = color.hsvValue
    }

    component ColorSlider: Slider {
        id: slider
        property color startColor: "black"
        property color endColor: "white"
        property bool rainbow: false
        Layout.fillWidth: true
        implicitHeight: 30
        from: 0; to: 1
        background: Rectangle {
            x: slider.leftPadding; y: (slider.height - height) / 2
            width: slider.availableWidth; height: 12; radius: 6
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: slider.rainbow ? "#ff0000" : slider.startColor }
                GradientStop { position: 0.167; color: slider.rainbow ? "#ffff00" : Qt.tint(slider.startColor, Qt.alpha(slider.endColor, 0.167)) }
                GradientStop { position: 0.333; color: slider.rainbow ? "#00ff00" : Qt.tint(slider.startColor, Qt.alpha(slider.endColor, 0.333)) }
                GradientStop { position: 0.5; color: slider.rainbow ? "#00ffff" : Qt.tint(slider.startColor, Qt.alpha(slider.endColor, 0.5)) }
                GradientStop { position: 0.667; color: slider.rainbow ? "#0000ff" : Qt.tint(slider.startColor, Qt.alpha(slider.endColor, 0.667)) }
                GradientStop { position: 0.833; color: slider.rainbow ? "#ff00ff" : Qt.tint(slider.startColor, Qt.alpha(slider.endColor, 0.833)) }
                GradientStop { position: 1; color: slider.rainbow ? "#ff0000" : slider.endColor }
            }
        }
        handle: Rectangle {
            x: slider.leftPadding + (slider.availableWidth - width) * slider.visualPosition
            y: (slider.height - height) / 2
            width: 23; height: 23; radius: 12
            color: "white"; border.width: 2
            border.color: slider.visualFocus ? theme.accentDeep : theme.divider
            Rectangle { anchors.centerIn: parent; width: 11; height: 11; radius: 6; color: picker.draftColor }
        }
    }

    contentItem: ColumnLayout {
        spacing: 14
        Label { text: "预设颜色"; color: theme.text2; font.pixelSize: theme.caption }
        GridLayout {
            id: presetGrid
            Layout.fillWidth: true
            columns: 6; columnSpacing: 10; rowSpacing: 10
            Repeater {
                model: picker.presets
                delegate: Button {
                    id: swatch
                    required property string modelData
                    required property int index
                    objectName: "accentPreset-" + index
                    Layout.fillWidth: true
                    Layout.preferredHeight: 34
                    Accessible.name: "主题色 " + modelData
                    onClicked: picker.setDraft(modelData)
                    background: Rectangle {
                        radius: 9; color: swatch.modelData
                        border.width: swatch.visualFocus || picker.draftColor.toString() === swatch.modelData ? 3 : 1
                        border.color: swatch.visualFocus || picker.draftColor.toString() === swatch.modelData ? theme.text1 : Qt.alpha(theme.text1, 0.08)
                    }
                }
            }
        }
        Rectangle { Layout.fillWidth: true; height: 1; color: theme.divider }
        RowLayout {
            spacing: 12
            Rectangle { Layout.preferredWidth: 48; Layout.preferredHeight: 42; radius: 10; color: picker.draftColor; border.color: theme.divider }
            ColumnLayout {
                spacing: 3
                Label { text: "自定义颜色"; color: theme.text1; font.weight: Font.DemiBold }
                Label { objectName: "accentHexPreview"; text: picker.draftColor.toString().toUpperCase(); color: theme.text2; font.pixelSize: theme.caption }
            }
            Item { Layout.fillWidth: true }
        }
        ColumnLayout {
            Layout.fillWidth: true; spacing: 2
            Label { text: "色相"; color: theme.text2; font.pixelSize: theme.caption }
            ColorSlider { objectName: "accentHue"; rainbow: true; value: picker.hue; Accessible.name: "色相"; onMoved: picker.hue = value }
            Label { text: "饱和度"; color: theme.text2; font.pixelSize: theme.caption }
            ColorSlider { objectName: "accentSaturation"; value: picker.saturation; startColor: Qt.hsva(picker.hue, 0, picker.brightness, 1); endColor: Qt.hsva(picker.hue, 1, picker.brightness, 1); Accessible.name: "饱和度"; onMoved: picker.saturation = value }
            Label { text: "明度"; color: theme.text2; font.pixelSize: theme.caption }
            ColorSlider { objectName: "accentBrightness"; value: picker.brightness; startColor: "black"; endColor: Qt.hsva(picker.hue, picker.saturation, 1, 1); Accessible.name: "明度"; onMoved: picker.brightness = value }
        }
    }
}
