import QtQuick

Item {
    id: group
    property string kind: "song"
    property int count: 6
    property int imageHeight: kind === "part" ? 0 : 48
    property int rowHeight: kind === "card" ? imageHeight + 51 : kind === "part" ? 46 : kind === "comment" ? 82 : 62
    implicitHeight: rowHeight * count
    clip: true
    Repeater {
        model: group.visible ? group.count : 0
        delegate: Item {
            required property int index
            width: group.width
            height: group.rowHeight
            y: index * height
            readonly property bool card: group.kind === "card"
            readonly property real textLeft: card ? 0 : thumb.width + 12
            Skeleton {
                id: thumb
                visible: height > 0
                height: group.imageHeight
                width: parent.card ? parent.width : group.kind === "search" ? 80 : height
                y: parent.card ? 0 : 7
                radius: group.kind === "comment" ? width/2 : 10
            }
            Skeleton {
                x: parent.textLeft
                y: parent.card ? thumb.height + 8 : 14
                width: (parent.width-x)*(0.68-parent.index%3*0.08)
                height: 12
            }
            Skeleton {
                visible: group.kind !== "part"
                x: parent.textLeft
                y: parent.card ? thumb.height + 29 : 36
                width: (parent.width-x)*(group.kind === "comment" ? 0.86 : 0.4)
                height: 10
            }
        }
    }
}
