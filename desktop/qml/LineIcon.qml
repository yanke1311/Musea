import QtQuick
import QtQuick.Shapes

Item {
    id: icon
    required property string name
    property color color: "#192824"
    implicitWidth: 20
    implicitHeight: 20
    readonly property var solidPaths: ({
        more: "M6.6 12 A1.6 1.6 0 1 0 3.4 12 A1.6 1.6 0 1 0 6.6 12 Z M13.6 12 A1.6 1.6 0 1 0 10.4 12 A1.6 1.6 0 1 0 13.6 12 Z M20.6 12 A1.6 1.6 0 1 0 17.4 12 A1.6 1.6 0 1 0 20.6 12 Z",
        play: "M8.1 5.7 Q8.1 4.1 9.6 5 L19.9 11 Q21.5 12 19.9 13 L9.6 19 Q8.1 19.9 8.1 18.3 Z",
        pause: "M7 5 H9 Q10.5 5 10.5 6.5 V17.5 Q10.5 19 9 19 H7 Q5.5 19 5.5 17.5 V6.5 Q5.5 5 7 5 Z M15 5 H17 Q18.5 5 18.5 6.5 V17.5 Q18.5 19 17 19 H15 Q13.5 19 13.5 17.5 V6.5 Q13.5 5 15 5 Z",
        previous: "M4.5 6 Q4.5 5 5.5 5 H6 Q7 5 7 6 V18 Q7 19 6 19 H5.5 Q4.5 19 4.5 18 Z M18.5 6.4 Q18.5 5.1 17.3 5.8 L8.7 11.1 Q7.3 12 8.7 12.9 L17.3 18.2 Q18.5 18.9 18.5 17.6 Z",
        next: "M19.5 6 Q19.5 5 18.5 5 H18 Q17 5 17 6 V18 Q17 19 18 19 H18.5 Q19.5 19 19.5 18 Z M5.5 6.4 Q5.5 5.1 6.7 5.8 L15.3 11.1 Q16.7 12 15.3 12.9 L6.7 18.2 Q5.5 18.9 5.5 17.6 Z",
        heartFill: "M12 20.4 L4.4 13.1 C0.7 9.6 2.9 4.6 7 4.6 C9.1 4.6 10.7 5.7 12 7.3 C13.3 5.7 14.9 4.6 17 4.6 C21.1 4.6 23.3 9.6 19.6 13.1 Z"
    })
    readonly property var linePaths: ({
        home: "M3.5 11 Q3.5 10 4.3 9.3 L10.7 4.4 Q12 3.4 13.3 4.4 L19.7 9.3 Q20.5 10 20.5 11 V18 Q20.5 20 18.5 20 H15 V15 Q15 14 14 14 H10 Q9 14 9 15 V20 H5.5 Q3.5 20 3.5 18 Z",
        search: "M17 10.5 A6.5 6.5 0 1 1 4 10.5 A6.5 6.5 0 1 1 17 10.5 M15.2 15.2 L20 20",
        library: "M6 4 H17 Q19 4 19 6 V18 Q19 20 17 20 H6 Q4 20 4 18 V6 Q4 4 6 4 M8 9 H15 M8 13 H15",
        back: "M14.5 5.5 L8 12 L14.5 18.5",
        forward: "M9.5 5.5 L16 12 L9.5 18.5",
        down: "M6 9 L12 15 L18 9",
        expand: "M14 5 H19 V10 M19 5 L14 10 M10 19 H5 V14 M5 19 L10 14",
        refresh: "M19 10 A7.4 7.4 0 1 0 18.7 15.8 M19 4.5 V10 H13.5",
        volume: "M4 9 H7 L12.5 5.5 V18.5 L7 15 H4 Z M16 9 Q19 12 16 15 M19 6.5 Q24 12 19 17.5",
        mute: "M4 9 H7 L12.5 5.5 V18.5 L7 15 H4 Z M16.5 9.5 L21 14.5 M21 9.5 L16.5 14.5",
        queue: "M4 6 H20 M4 12 H20 M4 18 H12 M16 15.5 L20 18 L16 20.5 Z",
        comment: "M21 11.5 C21 16.1 17 19.5 12 19.5 Q9.9 19.5 8.1 18.8 L4 21 L4.9 17 C3.7 15.6 3 13.7 3 11.5 C3 6.9 7 3.5 12 3.5 S21 6.9 21 11.5 Z M8 10 H16 M8 14 H13",
        heart: "M12 20.4 L4.4 13.1 C0.7 9.6 2.9 4.6 7 4.6 C9.1 4.6 10.7 5.7 12 7.3 C13.3 5.7 14.9 4.6 17 4.6 C21.1 4.6 23.3 9.6 19.6 13.1 Z",
        video: "M5.5 5 H18.5 Q20 5 20 6.5 V15 Q20 16.5 18.5 16.5 H5.5 Q4 16.5 4 15 V6.5 Q4 5 5.5 5 Z M9 20 H15 M10 8 L15 10.75 L10 13.5 Z",
        artwork: "M5.5 4 H18.5 Q20 4 20 5.5 V18.5 Q20 20 18.5 20 H5.5 Q4 20 4 18.5 V5.5 Q4 4 5.5 4 Z M4.5 16 L9.5 11 L13 14.5 L15.5 12 L19.5 16 M15.9 8.5 H16.1",
        close: "M6.5 6.5 L17.5 17.5 M17.5 6.5 L6.5 17.5",
        plus: "M12 5.5 V18.5 M5.5 12 H18.5",
        check: "M5.5 12 L10 16.5 L18.5 7.5",
        disc: "M20.5 12 A8.5 8.5 0 1 1 3.5 12 A8.5 8.5 0 1 1 20.5 12 M14 12 A2 2 0 1 1 10 12 A2 2 0 1 1 14 12",
        link: "M10 8 L13.7 4.3 A4.2 4.2 0 0 1 19.7 10.3 L16 14 M14 16 L10.3 19.7 A4.2 4.2 0 0 1 4.3 13.7 L8 10 M9 15 L15 9",
        account: "M16 8 A4 4 0 1 1 8 8 A4 4 0 1 1 16 8 M4.5 20 V18.5 Q4.5 15 8 15 H16 Q19.5 15 19.5 18.5 V20",
        music: "M10 17 V6 L19 4 V15 M10 17 C10 21 4 21 4 18 C4 15 10 14 10 17 M19 15 C19 19 13 19 13 16 C13 13 19 12 19 15",
        playing: "M6 10 V15 M12 5 V19 M18 8 V16",
        settings: "M12 3.5 L14.2 5.3 L17.1 5 L18.2 7.8 L20.7 9.3 L20 12 L20.7 14.7 L18.2 16.2 L17.1 19 L14.2 18.7 L12 20.5 L9.8 18.7 L6.9 19 L5.8 16.2 L3.3 14.7 L4 12 L3.3 9.3 L5.8 7.8 L6.9 5 L9.8 5.3 Z M15 12 A3 3 0 1 1 9 12 A3 3 0 1 1 15 12",
        palette: "M20.5 11.5 C20.5 7 16.8 3.5 12 3.5 C7.2 3.5 3.5 7.2 3.5 12 C3.5 16.8 7.2 20.5 12 20.5 H13.1 C14.6 20.5 15.6 19.1 14.9 17.9 L14.4 17 C13.8 15.9 14.6 14.5 15.9 14.5 H17.6 C19.3 14.5 20.5 13.2 20.5 11.5 Z M7.5 12 H7.6 M10 8 H10.1 M14.5 8 H14.6 M17.2 11 H17.3",
        order: "M4 6 H20 M4 12 H14 M4 18 H11 M15 16 L18 19 L21 16 M18 12 V19",
        repeat: "M4 10 V9 Q4 6 7 6 H20 M16 2.8 L20 6 L16 9.2 M20 14 V15 Q20 18 17 18 H4 M8 14.8 L4 18 L8 21.2",
        repeatOne: "M4 10 V9 Q4 6 7 6 H20 M16 2.8 L20 6 L16 9.2 M20 14 V15 Q20 18 17 18 H4 M8 14.8 L4 18 L8 21.2 M11 11 L12.5 10 V14.5",
        shuffle: "M4 6 H6 Q9 6 11 9.2 L14 14.8 Q16 18 19 18 H21 M17.5 14.8 L21 18 L17.5 21.2 M4 18 H6 Q8.1 18 9.5 16 M14.5 8 Q16 6 19 6 H21 M17.5 2.8 L21 6 L17.5 9.2"
    })

    Shape {
        // Antialias small vector edges without requiring window-wide MSAA.
        preferredRendererType: Shape.CurveRenderer
        anchors.centerIn: parent
        width: 24
        height: 24
        scale: Math.min(icon.width, icon.height) / 24
        ShapePath {
            readonly property bool solid: icon.solidPaths[icon.name] !== undefined
            fillColor: solid ? icon.color : "transparent"
            strokeColor: icon.color
            // 显式引用 icon.width（ShapePath 作用域看不到 Shape.scale）；
            // 缩放后有效线宽不足 1.25px 时按比例加粗，避免小尺寸下细线发虚毛刺
            strokeWidth: solid ? -1 : Math.max(1.9, 30 / Math.max(1, icon.width))
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg { path: icon.solidPaths[icon.name] || icon.linePaths[icon.name] || "" }
        }
    }
}
