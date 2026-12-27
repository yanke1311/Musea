import QtQuick
import QtQuick.Shapes

Item {
    id: badge
    required property string provider
    implicitWidth: 20
    implicitHeight: 20
    readonly property bool qq: provider === "qqmusic"
    readonly property bool cloud: provider === "netease"
    readonly property bool bili: provider === "bilibili"

    // 与 LineIcon 使用相同的曲线渲染器，直接按控件和屏幕像素密度绘制。
    Shape {
        anchors.centerIn: parent
        width: 24
        height: 24
        scale: Math.min(badge.width, badge.height) / 24
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeWidth: -1
            fillColor: badge.qq ? "#21c970" : "#fa3c49"
            PathSvg { path: badge.qq || badge.cloud ? "M12 1 A11 11 0 1 1 12 23 A11 11 0 1 1 12 1 Z" : "" }
        }
        ShapePath {
            strokeWidth: -1
            fillColor: "#ffdf3a"
            PathSvg { path: badge.qq ? "M4.9 12.8 A8 8 0 0 1 17.7 6.5 L15 10 L8 16 Z" : "" }
        }
        ShapePath {
            fillColor: badge.qq ? "white" : "transparent"
            strokeColor: badge.bili ? "#ee709a" : "white"
            strokeWidth: badge.qq ? -1 : Math.max(badge.bili ? 2.3 : 2, 30 / Math.max(1, badge.width))
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg {
                path: badge.bili ? "M7 2 L11 6 M17 2 L13 6 M6 6.3 H18 Q22 6.3 22 10.3 V17.7 Q22 21.7 18 21.7 H6 Q2 21.7 2 17.7 V10.3 Q2 6.3 6 6.3 Z M8 12 V15 M16 12 V15"
                    : badge.qq ? "M12.9 4.9 C13.7 7.9 18.9 7.9 18.9 12.1 C17.8 10.5 16.3 10.4 14.8 9.9 L15.4 15.1 C16 19.5 8.3 21.6 7.1 17.7 C6.2 14.6 9.7 12.6 12.7 13.1 L11.7 6.1 Z"
                    : badge.cloud ? "M15.8 5.3 C14.6 4 12 4.7 11.9 6.7 C11.9 8.1 14.8 12.2 13.6 14.5 C12.7 16.4 9.5 16.3 9.4 13.6 C9.3 11.2 13.2 7.7 16.4 10 C20.2 12.8 17.7 19.1 12.1 19.1 A6.7 6.7 0 0 1 9.1 6.4" : ""
            }
        }
    }
}
