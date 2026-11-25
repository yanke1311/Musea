import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: extras
    required property int dayNumber
    property bool motionEnabled: true
    signal search(string keyword)
    Theme { id: theme }
    spacing: 13

    property int artistOffset: 0
    property int letterOffset: 0
    readonly property var artists: [
        { name: "张敬轩", style: "粤语现场" }, { name: "孙燕姿", style: "华语流行" },
        { name: "坂本龙一", style: "电影原声" }, { name: "王菲", style: "华语流行" },
        { name: "Adele", style: "流行与灵魂乐" }, { name: "方大同", style: "华语 R&B" },
        { name: "陈奕迅", style: "粤语现场" }, { name: "宇多田光", style: "日语流行" },
        { name: "周杰伦", style: "华语流行" }, { name: "Norah Jones", style: "爵士与流行" },
        { name: "邓紫棋", style: "华语现场" }, { name: "BEYOND", style: "粤语摇滚" },
        { name: "莫文蔚", style: "华语流行" }, { name: "陈绮贞", style: "独立民谣" },
        { name: "久石让", style: "电影原声" }, { name: "林俊杰", style: "华语流行" },
        { name: "Taylor Swift", style: "流行与乡村" }, { name: "张学友", style: "港乐现场" },
        { name: "蔡健雅", style: "华语创作" }, { name: "王若琳", style: "爵士与流行" },
        { name: "五月天", style: "华语摇滚" }, { name: "张国荣", style: "港乐经典" },
        { name: "Aimer", style: "日语流行" }, { name: "李宗盛", style: "华语创作" }
    ]
    readonly property var letters: [
        { song: "给自己的情书", artist: "王菲", note: "给自己写一封信吧。疲惫的时候，也值得有人轻轻地说一句，今天已经够好了。" },
        { song: "遇见", artist: "孙燕姿", note: "来信写给正在等车的人。眼前的站牌只是其中一站，后面的路上还会有意想不到的相遇。" },
        { song: "这世界那么多人", artist: "莫文蔚", note: "想起一个人的时候，回忆常从一件小事开始。那天的光线、转角和没说完的话，都还记得。" },
        { song: "老街", artist: "李荣浩", note: "有时想念的是一条老街。店门换了招牌，回家的方向倒一直记得。" },
        { song: "如烟", artist: "五月天", note: "人走得再远，偶尔也会想回头看看。那些舍不得的日子，值得在记忆里慢一点经过。" },
        { song: "云烟成雨", artist: "房东的猫", note: "这封信想寄给陪过我们一程的人。后来各自有了新的日子，偶尔经过旧地方，还是会想问一句你好吗。" }
    ]
    readonly property int artistStart: ((dayNumber + artistOffset) % (artists.length / 6)) * 6
    readonly property var letter: letters[(dayNumber + letterOffset) % letters.length]

    RowLayout {
        Layout.fillWidth: true
        Label { text: "找艺人"; font.pixelSize: theme.title; font.weight: Font.Medium; color: theme.text1 }
        Item { Layout.fillWidth: true }
        MuseaButton { text: "换一组"; onClicked: extras.artistOffset++ }
    }
    GridLayout {
        Layout.fillWidth: true
        columns: width >= 760 ? 6 : 3
        columnSpacing: 10
        rowSpacing: 10
        Repeater {
            model: extras.artists.slice(extras.artistStart, extras.artistStart + 6)
            delegate: Button {
                id: artistTile
                required property int index
                required property var modelData
                objectName: "artistTile"
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                Layout.preferredHeight: 82
                padding: 11
                Accessible.name: "搜索" + modelData.name + "的音乐"
                onClicked: extras.search(modelData.name + " 音乐")
                background: Rectangle {
                    radius: 11
                    border.width: 1
                    border.color: artistTile.visualFocus ? theme.accentDeep : theme.divider
                    gradient: Gradient {
                        GradientStop { position: 0; color: artistTile.hovered ? theme.heroMid : artistTile.index % 2 ? theme.heroLight : theme.bgInset }
                        GradientStop { position: 1; color: theme.bgContent }
                    }
                }
                contentItem: ColumnLayout {
                    spacing: 3
                    Label {
                        Layout.fillWidth: true
                        text: artistTile.modelData.name
                        font.pixelSize: 16
                        font.weight: Font.DemiBold
                        color: theme.text1
                        elide: Text.ElideRight
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Label { Layout.fillWidth: true; text: artistTile.modelData.style; font.pixelSize: 11; color: theme.text2; elide: Text.ElideRight }
                        LineIcon { name: "forward"; Layout.preferredWidth: 13; Layout.preferredHeight: 13; color: theme.accentDeep }
                    }
                }
            }
        }
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.topMargin: 12
        Label { text: "听歌来信"; font.pixelSize: theme.title; font.weight: Font.Medium; color: theme.text1 }
        Item { Layout.fillWidth: true }
        MuseaButton { text: "下一封"; onClicked: extras.letterOffset++ }
    }
    Rectangle {
        id: letterCard
        Layout.fillWidth: true
        Layout.preferredHeight: Math.max(146, letterContents.implicitHeight + 36)
        radius: theme.radiusCard
        border.color: theme.divider
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0; color: theme.bgContent }
            GradientStop { position: 1; color: theme.heroMid }
        }
        HoverHandler { id: letterHover }
        RowLayout {
            id: letterContents
            anchors.fill: parent
            anchors.margins: 18
            spacing: 14
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 9
                Label {
                    id: letterText
                    Layout.fillWidth: true
                    text: extras.letter.note
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    font.pixelSize: 17
                    color: theme.text1
                    onTextChanged: if (extras.motionEnabled) swap.restart()
                    NumberAnimation { id: swap; target: letterText; property: "opacity"; from: 0.5; to: 1; duration: 210 }
                }
                Label {
                    Layout.fillWidth: true
                    text: "灵感来自《" + extras.letter.song + "》 · " + extras.letter.artist
                    textFormat: Text.PlainText
                    font.pixelSize: theme.caption
                    color: theme.text2
                    wrapMode: Text.Wrap
                }
                MuseaButton {
                    text: "搜索这首歌"
                    onClicked: extras.search(extras.letter.artist + " " + extras.letter.song)
                }
            }
            Item {
                Layout.preferredWidth: letterCard.width >= 620 ? 152 : 95
                Layout.preferredHeight: 98
                Accessible.ignored: true
                Rectangle {
                    width: 72
                    height: 62
                    x: (parent.width - width) / 2
                    y: letterHover.hovered && extras.motionEnabled ? 3 : 13
                    rotation: letterHover.hovered && extras.motionEnabled ? -9 : -5
                    radius: 5
                    color: theme.bgContent
                    border.color: theme.divider
                    Behavior on y { enabled: extras.motionEnabled; NumberAnimation { duration: 160; easing.type: Easing.OutCubic } }
                    Behavior on rotation { enabled: extras.motionEnabled; NumberAnimation { duration: 160; easing.type: Easing.OutCubic } }
                    Rectangle { x: 13; y: 16; width: 38; height: 2; radius: 1; color: theme.heroDeep }
                    Rectangle { x: 13; y: 25; width: 28; height: 2; radius: 1; color: theme.heroDeep }
                }
                Rectangle {
                    width: 88
                    height: 45
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 10
                    radius: 7
                    color: theme.heroDeep
                    border.color: Qt.alpha(theme.accentDeep, 0.16)
                    LineIcon { anchors.centerIn: parent; name: "heart"; width: 17; height: 17; color: theme.accentDeep }
                }
            }
        }
    }
}
