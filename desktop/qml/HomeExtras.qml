import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Effects
import QtQuick.Shapes

ColumnLayout {
    id: extras
    required property int dayNumber
    required property QtObject controller
    property bool motionEnabled: true
    property bool showArtists: true
    property bool artistsOnly: false
    property Item letterSlot
    signal search(string keyword)
    Theme { id: theme }
    spacing: 28

    property int artistOffset: 0
    property int letterOffset: 0
    // 没有已授权的在线评论来源时使用独立编辑短笺，不冒充平台用户评论。
    readonly property var letters: [
        { song: "海浪", artist: "deca joins", excerpt: "坐过一站也没关系。等这首歌放完，再沿着河边慢慢走回去，就当给自己多放了十分钟的假。" },
        { song: "旅行的意义", artist: "陈绮贞", excerpt: "列车穿过隧道，阳光一下落在对面的空座上。那一刻我才发现，耳机里的歌已经陪我走了好远。" }
    ]
    // 艺人列表来自 Controller：精选（内置保底）+ 热门（音乐区周榜）+ 猜你喜欢（以个人听歌为种子）
    readonly property var artists: extras.controller?.artistRows ?? []
    readonly property int artistPages: Math.max(1, Math.ceil(artists.length / 6))
    readonly property int artistStart: ((artistOffset % artistPages + artistPages) % artistPages) * 6
    readonly property var letterService: extras.controller?.listeningLetters
    readonly property var onlineLetter: letterService?.current
    readonly property bool hasOnlineLetter: !!onlineLetter?.id
    readonly property bool canChangeLetter: !hasOnlineLetter || letterService.canAdvance
    readonly property var letter: hasOnlineLetter ? onlineLetter : letters[(dayNumber + letterOffset) % letters.length]

    function changeLetter() {
        if (hasOnlineLetter)
            letterService.advance()
        else
            letterOffset = (letterOffset + 1) % letters.length
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: extras.showArtists && extras.artists.length > 0
        spacing: 12
        RowLayout {
            Layout.fillWidth: true
            Label { objectName: "artistHeading"; text: extras.controller.biliActive ? "音乐 UP 主" : "找艺人与音乐 UP 主"; font.pixelSize: theme.title; font.weight: Font.DemiBold; color: theme.text1 }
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
        visible: !extras.artistsOnly
        objectName: "homeLetter"
        parent: extras.letterSlot || extras
        Layout.fillWidth: true
        spacing: 12

        Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 1; color: theme.divider }
        RowLayout {
            Layout.fillWidth: true
            spacing: 7
            Rectangle { Layout.preferredWidth: 12; Layout.preferredHeight: 2; radius: 1; color: theme.accent }
            Label {
                text: "听歌来信"
                color: theme.accentDeep
                font.pixelSize: 11
                font.weight: Font.Bold
                font.letterSpacing: 2
            }
        }

        // 信纸容器：暖白底 + 横线底纹，承载引文与换信动效
        Rectangle {
            id: letterPaper
            objectName: "letterPaper"
            Layout.fillWidth: true
            implicitHeight: paperContent.implicitHeight + 24
            radius: theme.radiusCard
            color: Qt.tint(theme.bgContent, Qt.alpha(theme.accentDeep, 0.05))
            border.width: 1
            border.color: Qt.alpha(theme.accentDeep, 0.14)

            // 信纸横线底纹（间距与引文行高 17px * 1.45 ≈ 25px 对齐）
            Canvas {
                id: paperLines
                anchors.fill: parent
                anchors.margins: 12
                onPaint: {
                    const ctx = getContext("2d")
                    ctx.clearRect(0, 0, width, height)
                    ctx.strokeStyle = Qt.rgba(theme.accentDeep.r, theme.accentDeep.g, theme.accentDeep.b, 0.10)
                    ctx.lineWidth = 1
                    const gap = 25
                    for (let y = gap; y < height; y += gap) {
                        ctx.beginPath()
                        ctx.moveTo(0, y)
                        ctx.lineTo(width, y)
                        ctx.stroke()
                    }
                }
                Connections {
                    target: theme
                    function onAccentDeepChanged() { paperLines.requestPaint() }
                }
                onWidthChanged: requestPaint()
                onHeightChanged: requestPaint()
                Component.onCompleted: requestPaint()
            }

            ColumnLayout {
                id: paperContent
                anchors.fill: parent
                anchors.margins: 12
                spacing: 5

                Item {
                    id: letterStage
                    Layout.fillWidth: true
                    readonly property bool showPostalDetails: width >= 420
                    implicitHeight: Math.max(letterText.implicitHeight, showPostalDetails ? 80 : 0)
                    clip: true

                    Label {
                        id: letterText
                        anchors.fill: parent
                        anchors.rightMargin: letterStage.showPostalDetails ? 150 : 0
                        text: {
                            const quoteColor = Qt.tint(theme.bgContent, Qt.alpha(theme.accentDeep, 0.55))
                            const quote = '<span style="font-family:Georgia; font-size:30px; color:' + quoteColor + '">'
                            const excerpt = extras.letter.excerpt.replace(/&/g, "&amp;")
                                .replace(/</g, "&lt;").replace(/>/g, "&gt;")
                            return quote + "“</span>" + excerpt + quote + "”</span>"
                        }
                        textFormat: Text.RichText
                        wrapMode: Text.Wrap
                        lineHeight: 1.45
                        font.family: Qt.platform.os === "osx" ? "Songti SC" : "Noto Serif CJK SC"
                        font.pixelSize: 17
                        color: theme.text1
                        transform: Translate { id: letterTravel }
                    }
                    // 邮戳：圆形虚线章，旋转 -8°，换信时最后一段「盖下」
                    Item {
                        id: postmark
                        visible: letterStage.showPostalDetails
                        anchors.right: parent.right
                        anchors.rightMargin: 66
                        anchors.top: parent.top
                        anchors.topMargin: 3
                        width: 74
                        height: 74
                        rotation: -8
                        opacity: 0.85
                        transformOrigin: Item.Center
                        // 虚线内圈：Canvas 与信纸横线同一技术栈，避免 ShapePath 弧线在软件渲染下的兼容差异
                        Canvas {
                            id: postmarkRing
                            anchors.fill: parent
                            anchors.margins: 6
                            onPaint: {
                                const ctx = getContext("2d")
                                ctx.clearRect(0, 0, width, height)
                                ctx.strokeStyle = Qt.rgba(theme.accentDeep.r, theme.accentDeep.g, theme.accentDeep.b, 0.5)
                                ctx.lineWidth = 1
                                ctx.setLineDash([3, 3])
                                ctx.beginPath()
                                ctx.arc(width / 2, height / 2, Math.min(width, height) / 2 - 1, 0, Math.PI * 2)
                                ctx.stroke()
                            }
                            Connections {
                                target: theme
                                function onAccentDeepChanged() { postmarkRing.requestPaint() }
                            }
                            Component.onCompleted: requestPaint()
                        }
                        ColumnLayout {
                            anchors.centerIn: parent
                            spacing: 0
                            Label { Layout.alignment: Qt.AlignHCenter; text: "MUSEA"; font.pixelSize: 9; font.weight: Font.Bold; font.letterSpacing: 1.5; color: Qt.alpha(theme.accentDeep, 0.6) }
                            Label { Layout.alignment: Qt.AlignHCenter; text: "今日来信"; font.pixelSize: 8; color: Qt.alpha(theme.accentDeep, 0.55) }
                            Label { id: postmarkDate; Layout.alignment: Qt.AlignHCenter; text: Qt.formatDate(new Date(), "MM-dd"); font.letterSpacing: 1; font.pixelSize: 8; color: Qt.alpha(theme.accentDeep, 0.5) }
                        }
                    }
                    // 邮票：锯齿边白底 + 主题色渐变块 + 「听歌来信」小字
                    Rectangle {
                        id: stamp
                        visible: letterStage.showPostalDetails
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.topMargin: -2
                        width: 56
                        height: 66
                        rotation: 3
                        radius: 3
                        color: theme.bgContent
                        border.width: 1
                        border.color: Qt.alpha(theme.accentDeep, 0.35)
                        // 锯齿穿孔：左右两列小圆点挖孔感
                        Repeater {
                            model: 6
                            Rectangle {
                                required property int index
                                x: -2.5
                                y: 6 + index * 10
                                width: 5
                                height: 5
                                radius: 2.5
                                color: letterPaper.color
                            }
                        }
                        Repeater {
                            model: 6
                            Rectangle {
                                required property int index
                                x: stamp.width - 2.5
                                y: 6 + index * 10
                                width: 5
                                height: 5
                                radius: 2.5
                                color: letterPaper.color
                            }
                        }
                        ColumnLayout {
                            anchors.fill: parent
                            anchors.margins: 7
                            spacing: 4
                            Rectangle {
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                radius: 2
                                gradient: Gradient {
                                    GradientStop { position: 0; color: theme.accentDeep }
                                    GradientStop { position: 1; color: theme.accent }
                                }
                            }
                            Label { Layout.alignment: Qt.AlignHCenter; text: "听歌来信"; font.pixelSize: 7; color: Qt.alpha(theme.accentDeep, 0.75) }
                        }
                    }
                    // 换信三段动效：旧信飞出右上 → 新信自左下滑入 → 邮戳重新盖下
                    SequentialAnimation {
                        id: letterSwap
                        // 第一段：旧信淡出并飞向右上
                        ParallelAnimation {
                            NumberAnimation { target: letterText; property: "opacity"; to: 0; duration: 160; easing.type: Easing.InQuad }
                            NumberAnimation { target: letterTravel; property: "x"; to: 46; duration: 160; easing.type: Easing.InQuad }
                            NumberAnimation { target: letterTravel; property: "y"; to: -26; duration: 160; easing.type: Easing.InQuad }
                        }
                        ScriptAction { script: extras.changeLetter() }
                        // 新信从左下滑入，结束时回到正文原位。
                        ParallelAnimation {
                            NumberAnimation { target: letterTravel; property: "x"; from: -30; to: 0; duration: 280; easing.type: Easing.OutCubic }
                            NumberAnimation { target: letterTravel; property: "y"; from: 26; to: 0; duration: 280; easing.type: Easing.OutCubic }
                            NumberAnimation { target: letterText; property: "opacity"; to: 1; duration: 240; easing.type: Easing.OutCubic }
                        }
                        // 第三段：邮戳重新盖下
                        ParallelAnimation {
                            NumberAnimation { target: postmark; property: "scale"; from: 1.6; to: 1; duration: 260; easing.type: Easing.OutBack }
                            NumberAnimation { target: postmark; property: "opacity"; from: 0; to: 0.85; duration: 200 }
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    Layout.leftMargin: 8
                    spacing: 8
                    Label {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: "《" + extras.letter.song + "》 · " + extras.letter.artist
                            + (extras.hasOnlineLetter ? " · " + extras.letter.album + " · 网易云音乐热评节选" : " · Musea 编辑来信")
                        textFormat: Text.PlainText
                        font.pixelSize: theme.caption
                        color: theme.text2
                        wrapMode: Text.Wrap
                    }
                    MuseaButton {
                        text: "换一封 →"
                        enabled: !letterSwap.running && extras.canChangeLetter
                        onClicked: {
                            if (extras.motionEnabled) letterSwap.start()
                            else extras.changeLetter()
                        }
                    }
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
