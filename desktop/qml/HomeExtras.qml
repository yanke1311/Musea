import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Effects

ColumnLayout {
    id: extras
    required property int dayNumber
    required property QtObject controller
    property bool motionEnabled: true
    property Item letterSlot
    signal search(string keyword)
    Theme { id: theme }
    spacing: 28

    property int artistOffset: 0
    property int letterOffset: 0
    // 艺人列表来自 Controller：精选（内置保底）+ 热门（音乐区周榜）+ 猜你喜欢（以个人听歌为种子）
    readonly property var artists: extras.controller?.artistRows ?? []
    readonly property var letters: [
        { song: "给自己的情书", artist: "王菲", note: "给自己写一封信吧。疲惫的时候，也值得有人轻轻地说一句，今天已经够好了。" },
        { song: "遇见", artist: "孙燕姿", note: "来信写给正在等车的人。眼前的站牌只是其中一站，后面的路上还会有意想不到的相遇。" },
        { song: "这世界那么多人", artist: "莫文蔚", note: "想起一个人的时候，回忆常从一件小事开始。那天的光线、转角和没说完的话，都还记得。" },
        { song: "老街", artist: "李荣浩", note: "有时想念的是一条老街。店门换了招牌，回家的方向倒一直记得。" },
        { song: "如烟", artist: "五月天", note: "人走得再远，偶尔也会想回头看看。那些舍不得的日子，值得在记忆里慢一点经过。" },
        { song: "云烟成雨", artist: "房东的猫", note: "这封信想寄给陪过我们一程的人。后来各自有了新的日子，偶尔经过旧地方，还是会想问一句你好吗。" }
    ]
    readonly property int artistPages: Math.max(1, Math.ceil(artists.length / 6))
    readonly property int artistStart: ((artistOffset % artistPages + artistPages) % artistPages) * 6
    readonly property var letter: letters[(dayNumber + letterOffset) % letters.length]

    ColumnLayout {
        Layout.fillWidth: true
        spacing: 12
        RowLayout {
            Layout.fillWidth: true
            Label { objectName: "artistHeading"; text: "找艺人与音乐 UP 主"; font.pixelSize: theme.title; font.weight: Font.DemiBold; color: theme.text1 }
            Item { Layout.fillWidth: true }
            MuseaButton { objectName: "nextArtistPage"; text: "换一组"; onClicked: extras.artistOffset = (extras.artistOffset + 1) % extras.artistPages }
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
                    readonly property var hue: theme.hueFor(modelData.name)
                    objectName: "artistTile"
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    Layout.preferredHeight: 82
                    padding: 12
                    Accessible.name: "搜索" + modelData.name + "的音乐"
                    onClicked: extras.search(modelData.name + " 音乐")
                    background: Rectangle {
                        radius: theme.radiusCard
                        border.width: 1
                        border.color: artistTile.visualFocus ? theme.accentDeep : Qt.rgba(0, 0, 0, 0.05)
                        gradient: Gradient {
                            GradientStop { position: 0; color: artistTile.hue.tint }
                            GradientStop { position: 1; color: theme.bgContent }
                        }
                        layer.enabled: true
                        layer.effect: MultiEffect {
                            shadowEnabled: artistTile.hovered
                            shadowColor: Qt.rgba(0, 0, 0, theme.elevation1.alpha)
                            shadowBlur: theme.elevation1.blur
                            shadowVerticalOffset: theme.elevation1.offset
                        }
                    }
                    transform: Translate {
                        y: extras.motionEnabled && artistTile.hovered ? -2 : 0
                        Behavior on y { enabled: extras.motionEnabled; NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
                    }
                    contentItem: RowLayout {
                        spacing: 10
                        Rectangle {
                            Layout.preferredWidth: 42
                            Layout.preferredHeight: 42
                            radius: height / 2
                            gradient: Gradient {
                                GradientStop { position: 0; color: artistTile.hue.top }
                                GradientStop { position: 1; color: artistTile.hue.deep }
                            }
                            Label {
                                anchors.centerIn: parent
                                text: artistTile.modelData.name.charAt(0).toUpperCase()
                                font.pixelSize: 16
                                font.weight: Font.DemiBold
                                color: "#ffffff"
                            }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 3
                            Label {
                                Layout.fillWidth: true
                                text: artistTile.modelData.name
                                font.pixelSize: 15
                                font.weight: Font.DemiBold
                                color: theme.text1
                                elide: Text.ElideRight
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                Label { objectName: "artistTag"; Layout.fillWidth: true; text: artistTile.modelData.tag; font.pixelSize: 11; color: theme.text2; elide: Text.ElideRight }
                                LineIcon { name: "forward"; Layout.preferredWidth: 13; Layout.preferredHeight: 13; color: artistTile.hue.deep }
                            }
                        }
                    }
                }
            }
        }
    }

    ColumnLayout {
        id: letterSection
        objectName: "homeLetter"
        parent: extras.letterSlot || extras
        Layout.fillWidth: true
        spacing: 12

        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: theme.divider }
        RowLayout {
            Layout.fillWidth: true
            spacing: width >= 560 ? 26 : 12
            RowLayout {
                Layout.alignment: Qt.AlignTop
                Layout.topMargin: 5
                Layout.preferredWidth: letterSection.width >= 560 ? 112 : implicitWidth
                spacing: 7
                Rectangle { Layout.preferredWidth: 12; Layout.preferredHeight: 2; radius: 1; color: theme.accent }
                Label {
                    text: "听歌来信"
                    color: theme.accentDeep
                    font.pixelSize: 11
                    font.weight: Font.Bold
                    font.letterSpacing: 2
                }
                Item { Layout.fillWidth: true }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 5
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 5
                    Label {
                        Layout.alignment: Qt.AlignTop
                        text: "“"
                        font.family: "Georgia"
                        font.pixelSize: 30
                        color: Qt.alpha(theme.accentDeep, 0.55)
                        Accessible.ignored: true
                    }
                    Label {
                        id: letterText
                        Layout.fillWidth: true
                        Layout.alignment: Qt.AlignTop
                        text: extras.letter.note
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        lineHeight: 1.45
                        font.family: Qt.platform.os === "osx" ? "Songti SC" : "Noto Serif CJK SC"
                        font.pixelSize: 17
                        color: theme.text1
                        onTextChanged: if (extras.motionEnabled) swap.restart()
                        NumberAnimation { id: swap; target: letterText; property: "opacity"; from: 0.5; to: 1; duration: 210 }
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    Layout.leftMargin: 20
                    spacing: 8
                    Label {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: "灵感来自《" + extras.letter.song + "》 · " + extras.letter.artist
                        textFormat: Text.PlainText
                        font.pixelSize: theme.caption
                        color: theme.text2
                        wrapMode: Text.Wrap
                    }
                    MuseaButton { text: "换一封 →"; onClicked: extras.letterOffset++ }
                    MuseaButton {
                        text: "搜索这首歌"
                        emphasis: "primary"
                        onClicked: extras.search(extras.letter.artist + " " + extras.letter.song)
                    }
                }
            }
        }
    }
}
