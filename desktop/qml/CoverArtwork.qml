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
    color: image.status === Image.Ready || image.status === Image.Loading ? "transparent" : palette.bgInset
    Theme { id: palette }

    Skeleton { anchors.fill: parent; radius: artwork.radius; visible: image.status === Image.Loading }
    LineIcon {
        objectName: "coverPlaceholder"
        anchors.centerIn: parent
        name: "music"
        color: artwork.placeholderInk
        visible: image.status === Image.Null || image.status === Image.Error
    }
    Image {
        id: image
        anchors.fill: parent
        sourceSize.width: artwork.decodeWidth
        asynchronous: !String(source).startsWith("file:")
        fillMode: Image.PreserveAspectCrop
        visible: status === Image.Ready
        opacity: visible ? 1 : 0
        Behavior on opacity { enabled: !ThemePalette.reduceMotion; NumberAnimation { duration: 180 } }
        layer.enabled: visible && artwork.radius > 0 && GraphicsInfo.api !== GraphicsInfo.Software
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
