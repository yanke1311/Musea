import QtQuick
import QtQuick.Effects

Rectangle {
    id: artwork
    property alias source: image.source
    property int decodeWidth: Math.ceil(width * 2)
    property color placeholderInk: palette.accentDeep
    readonly property alias status: image.status
    antialiasing: true
    radius: palette.radiusCover
    color: image.status === Image.Ready ? "transparent" : palette.bgInset
    Theme { id: palette }

    LineIcon {
        objectName: "coverPlaceholder"
        anchors.centerIn: parent
        name: "music"
        color: artwork.placeholderInk
        visible: image.status !== Image.Ready
    }
    Image {
        id: image
        anchors.fill: parent
        sourceSize.width: artwork.decodeWidth
        asynchronous: !String(source).startsWith("file:")
        fillMode: Image.PreserveAspectCrop
        visible: status === Image.Ready
        layer.enabled: visible && artwork.radius > 0
        layer.effect: MultiEffect {
            autoPaddingEnabled: false
            maskEnabled: true
            maskSource: mask
            // Keep fractional coverage at the rounded edge.
            maskThresholdMin: 0.5
            maskSpreadAtMin: 1
        }
    }
    Rectangle { id: mask; anchors.fill: parent; radius: artwork.radius; antialiasing: true; visible: false; layer.enabled: true }
}
