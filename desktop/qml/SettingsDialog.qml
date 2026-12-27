pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

MuseaDialog {
    id: dialog
    required property QtObject controller
    required property QtObject preferences
    property QtObject updates: null
    signal requestAccount(string provider)
    signal requestWindowReset()
    signal requestCustomAccent(Item source)
    Theme {
        id: theme
    }
    preferredWidth: 960
    height: parent ? Math.min(620, parent.height - 32) : 620
    // 内容贴边铺满，但为外框边线留出同样的宽度，避免左右与底部的边框被内容背景盖住。
    readonly property int frame: 1
    topPadding: 0
    leftPadding: frame
    rightPadding: frame
    bottomPadding: frame
    headerTopPadding: 12
    headerBottomPadding: 12
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    focusTarget: categoryRail.itemAt(section)
    property int section: 0
    readonly property var categories: [
        {
            title: "播放",
            icon: "music",
            description: "调整歌曲播放顺序和音量。"
        },
        {
            title: "外观",
            icon: "palette",
            description: "选择主题，调整窗口材质、字号和界面动效。"
        },
        {
            title: "歌词",
            icon: "music",
            description: "调整沉浸页歌词的显示与时间。"
        },
        { title: "音源插件", icon: "playing", description: "管理参与搜索、推荐和播放的来源。" },
        { title: "账号", icon: "account", description: "点选账号设置首页显示名。QQ 音乐与网易云音乐使用非官方接口，可播放内容以账号权限为准。" + (["osx", "windows"].includes(Qt.platform.os) ? "登录态保存在系统凭据库，退出账号时清除。" : "扫码仅本次运行有效。") },
        { title: "快捷键", icon: "search", description: "查看主窗口可用的快捷键。" },
        { title: "关于", icon: "refresh", description: "查看当前版本及更新信息。" }
    ]
    readonly property var sources: controller.providers ?? []
    readonly property var accounts: controller.activeAccounts ?? []
    function presentSection(index, source) {
        section = index
        present(source)
    }
    onClosed: section = 0
    title: "设置"
    symbol: "settings"
    background: Rectangle {
        radius: theme.radiusLg
        color: theme.bgContent
        border.color: theme.divider
    }

    component SettingChoice: ComboBox {
        id: choice
        Layout.preferredWidth: 112
        Layout.preferredHeight: 31
        padding: 0
        leftPadding: 11
        rightPadding: 30
        contentItem: Label {
            text: choice.displayText
            color: choice.enabled ? theme.text1 : theme.text2
            font.pixelSize: Math.round(13 * theme.fontScale)
            verticalAlignment: Text.AlignVCenter
        }
        indicator: LineIcon {
            name: "down"
            x: choice.width - width - 10
            y: (choice.height - height) / 2
            width: 15
            height: 15
            color: theme.text2
            rotation: choice.popup.visible ? 180 : 0
        }
        background: Rectangle {
            radius: 10
            color: choice.down ? theme.accentSoft : theme.bgInset
            border.width: 1
            border.color: choice.visualFocus ? theme.accentDeep : theme.divider
        }
        delegate: ItemDelegate {
            id: option
            required property string modelData
            required property int index
            width: ListView.view.width
            height: 32
            leftPadding: 8
            text: modelData
            font.pixelSize: Math.round(13 * theme.fontScale)
            highlighted: choice.highlightedIndex === index
            background: Rectangle {
                radius: 6
                color: option.highlighted || option.hovered ? theme.bgHover : choice.currentIndex === option.index ? theme.accentSoft : "transparent"
            }
        }
        popup: Popup {
            width: choice.width
            y: choice.height + 4
            topMargin: 8
            bottomMargin: 8
            padding: 4
            contentItem: ListView {
                implicitHeight: contentHeight
                model: choice.delegateModel
                currentIndex: choice.highlightedIndex
                clip: true
            }
            background: Rectangle {
                radius: 9
                color: theme.bgContent
                border.color: theme.divider
            }
        }
    }

    component SettingSwitch: Switch {
        id: toggle
        Layout.preferredWidth: 46
        Layout.preferredHeight: 32
        padding: 0
        indicator: Rectangle {
            width: 42
            height: 25
            anchors.centerIn: parent
            radius: height / 2
            color: toggle.checked ? theme.accent : theme.bgInset
            border.width: 1
            border.color: toggle.visualFocus ? theme.accentDeep : theme.divider
            Rectangle {
                width: 19
                height: 19
                radius: width / 2
                x: 3 + (parent.width - width - 6) * toggle.visualPosition
                anchors.verticalCenter: parent.verticalCenter
                color: theme.bgContent
                border.color: theme.divider
            }
        }
    }

    component SettingRange: RowLayout {
        id: settingRange
        required property string identifier
        required property string label
        property string units: ""
        property string displayValue: Math.round(value) + units
        property alias from: range.from
        property alias to: range.to
        property alias stepSize: range.stepSize
        property alias value: range.value
        signal moved()
        spacing: 8
        Slider {
            id: range
            objectName: "settingsRange-" + settingRange.identifier
            Layout.preferredWidth: Math.min(146, paneScroll.availableWidth * 0.28)
            Layout.preferredHeight: 32
            snapMode: Slider.SnapAlways
            Accessible.name: settingRange.label
            onMoved: settingRange.moved()
        background: Rectangle {
            x: range.leftPadding
            y: (range.height - height) / 2
            width: range.availableWidth
            height: 5
            radius: 3
            color: theme.divider
            Rectangle {
                width: parent.width * range.visualPosition
                height: parent.height
                radius: parent.radius
                color: theme.accent
            }
        }
        handle: Rectangle {
            width: 17
            height: 17
            radius: width / 2
            x: range.leftPadding + (range.availableWidth - width) * range.visualPosition
            y: (range.height - height) / 2
            color: theme.bgContent
            border.color: range.visualFocus ? theme.accentDeep : theme.accent
            border.width: 4
        }
        }
        Label {
            Layout.preferredWidth: Math.max(57, implicitWidth)
            horizontalAlignment: Text.AlignRight
            text: settingRange.displayValue
            color: theme.text2
        }
    }

    component SettingCard: Control {
        id: card
        default property alias rows: rowsLayout.data
        Layout.fillWidth: true
        padding: 0
        background: Rectangle {
            radius: theme.radiusCard
            color: theme.bgContent
            border.color: theme.divider
        }
        contentItem: ColumnLayout {
            id: rowsLayout
            spacing: 0
        }
    }

    component SettingRow: Item {
        id: settingRow
        default property alias controls: controlsLayout.data
        property alias label: rowLabel.text
        property bool divided: true
        Layout.fillWidth: true
        implicitHeight: controlsLayout.implicitHeight + 22
        Rectangle {
            visible: settingRow.divided
            width: parent.width
            height: 1
            color: theme.divider
        }
        RowLayout {
            id: controlsLayout
            anchors.fill: parent
            anchors.leftMargin: 18
            anchors.rightMargin: 18
            spacing: 10
            Label {
                id: rowLabel
                Layout.fillWidth: true
                color: theme.text1
                font.pixelSize: theme.body
                font.weight: Font.DemiBold
                wrapMode: Text.Wrap
            }
        }
    }

    contentItem: RowLayout {
        spacing: 0
        Rectangle {
            Layout.preferredWidth: dialog.width < 570 ? 102 : 186
            Layout.fillHeight: true
            color: theme.bgInset
            bottomLeftRadius: theme.radiusLg - dialog.frame
            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 10
                spacing: 2
                Repeater {
                    id: categoryRail
                    model: dialog.categories.length
                    delegate: Button {
                        id: category
                        required property int index
                        readonly property var entry: dialog.categories[index]
                        Layout.fillWidth: true
                        Layout.preferredHeight: 36
                        horizontalPadding: 10
                        objectName: "settingsCategory-" + index
                        readonly property bool selected: dialog.section === index
                        Accessible.role: Accessible.PageTab
                        Accessible.selected: selected
                        text: entry.title
                        onClicked: dialog.section = index
                        contentItem: RowLayout {
                            spacing: 10
                            LineIcon {
                                name: category.entry.icon
                                color: category.selected ? theme.accentInk : theme.text2
                                Layout.preferredWidth: 16
                                Layout.preferredHeight: 16
                            }
                            Label {
                                Layout.fillWidth: true
                                text: category.text
                                color: category.selected ? theme.accentInk : theme.text1
                                font.pixelSize: theme.body
                                font.weight: category.selected ? Font.DemiBold : Font.Normal
                            }
                        }
                        background: Rectangle {
                            radius: 12
                            color: category.selected ? theme.accent : category.hovered ? theme.bgHover : "transparent"
                            border.width: category.visualFocus ? 1 : 0
                            border.color: theme.accentDeep
                        }
                    }
                }
                Item {
                    Layout.fillHeight: true
                }
            }
        }
        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            color: theme.bgWindow
            bottomRightRadius: theme.radiusLg - dialog.frame
            ScrollView {
                id: paneScroll
                anchors.fill: parent
                clip: true
                contentWidth: availableWidth
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                Connections {
                    target: dialog
                    function onSectionChanged() {
                        paneScroll.ScrollBar.vertical.position = 0;
                    }
                }
                ColumnLayout {
                    width: paneScroll.availableWidth
                    spacing: 0
                    Label {
                        Layout.fillWidth: true
                        Layout.leftMargin: 24
                        Layout.rightMargin: 24
                        Layout.topMargin: 18
                        text: dialog.categories[dialog.section].title
                        font.pixelSize: 19
                        font.weight: Font.Bold
                        color: theme.text1
                    }
                    Label {
                        Layout.fillWidth: true
                        Layout.leftMargin: 24
                        Layout.rightMargin: 24
                        Layout.topMargin: 4
                        Layout.bottomMargin: 18
                        text: dialog.categories[dialog.section].description
                        font.pixelSize: theme.caption
                        color: theme.text2
                        wrapMode: Text.Wrap
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: dialog.width < 570 ? 14 : 24
                        Layout.rightMargin: Layout.leftMargin
                        Layout.bottomMargin: 22
                        spacing: 14
                        SettingCard {
                            visible: dialog.section === 0
                            SettingRow {
                                label: "只显示可完整播放的歌曲"
                                SettingSwitch {
                                    checked: dialog.controller.playableOnly ?? true
                                    Accessible.name: "只显示可完整播放的歌曲"
                                    onToggled: dialog.controller.configureProvider("playableOnly", checked ? "on" : "off")
                                }
                            }
                            SettingRow {
                                label: "播放顺序"
                                divided: false
                                SettingChoice {
                                    model: theme.playOrderNames
                                    currentIndex: dialog.controller.playOrder
                                    enabled: dialog.controller.canSetPlayOrder
                                    Accessible.name: "播放顺序"
                                    onActivated: index => dialog.controller.setPlayOrder(index)
                                }
                            }
                            SettingRow {
                                label: "音量"
                                SettingRange {
                                    identifier: "volume"
                                    label: "播放音量"
                                    from: 0; to: 1; stepSize: 0.01
                                    value: dialog.controller.volume
                                    displayValue: Math.round(value * 100) + "%"
                                    onMoved: dialog.controller.setVolume(value)
                                }
                            }
                        }
                        SettingCard {
                            visible: dialog.section === 1
                            ColumnLayout {
                                Layout.fillWidth: true
                                Layout.leftMargin: 18
                                Layout.rightMargin: 18
                                Layout.topMargin: 12
                                Layout.bottomMargin: 12
                                spacing: 10
                                Label {
                                    text: "主题"
                                    color: theme.text1
                                    font.pixelSize: theme.body
                                    font.weight: Font.DemiBold
                                }
                                Flow {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    Repeater {
                                        objectName: "themeOptions"
                                        model: ThemePalette.themes
                                        delegate: Button {
                                            id: swatch
                                            required property var modelData
                                            objectName: "themeOption-" + modelData.id
                                            implicitHeight: 34
                                            horizontalPadding: 9
                                            checkable: true
                                            autoExclusive: true
                                            checked: dialog.preferences.themeId === modelData.id
                                            text: modelData.name
                                            Accessible.name: modelData.name + "主题"
                                            onClicked: dialog.preferences.themeId = modelData.id
                                            contentItem: RowLayout {
                                                spacing: 5
                                                Rectangle {
                                                    Layout.preferredWidth: 11
                                                    Layout.preferredHeight: 11
                                                    radius: width / 2
                                                    color: swatch.modelData.accent
                                                    border.color: swatch.modelData.ink
                                                }
                                                Label {
                                                    text: swatch.text
                                                    font.pixelSize: theme.caption
                                                    color: theme.text1
                                                }
                                            }
                                            background: Rectangle {
                                                radius: 8
                                                color: swatch.checked ? theme.accentSoft : swatch.hovered ? theme.bgHover : theme.bgContent
                                                border.color: swatch.checked || swatch.visualFocus ? theme.accentDeep : theme.divider
                                            }
                                        }
                                    }
                                    Button {
                                        id: customSwatch
                                        objectName: "themeOption-custom"
                                        implicitHeight: 34
                                        horizontalPadding: 9
                                        text: "自定义…"
                                        Accessible.name: "选择自定义主题色"
                                        onClicked: dialog.requestCustomAccent(customSwatch)
                                        contentItem: RowLayout {
                                            spacing: 5
                                            Rectangle {
                                                Layout.preferredWidth: 11
                                                Layout.preferredHeight: 11
                                                radius: width / 2
                                                color: dialog.preferences.customAccent ?? "#10ce66"
                                                border.color: theme.divider
                                            }
                                            Label {
                                                text: customSwatch.text
                                                font.pixelSize: theme.caption
                                                color: theme.text1
                                            }
                                        }
                                        background: Rectangle {
                                            radius: 8
                                            color: dialog.preferences.themeId === "custom" ? theme.accentSoft : customSwatch.hovered ? theme.bgHover : theme.bgContent
                                            border.color: dialog.preferences.themeId === "custom" || customSwatch.visualFocus ? theme.accentDeep : theme.divider
                                        }
                                    }
                                }
                            }
                            SettingRow {
                                label: "深色外观"
                                SettingSwitch {
                                    objectName: "darkTheme"
                                    checked: dialog.preferences.dark === true
                                    Accessible.name: "深色外观"
                                    onToggled: dialog.preferences.dark = checked
                                }
                            }
                            SettingRow {
                                visible: Qt.platform.os === "windows" || Qt.platform.os === "linux"
                                label: "沉浸式标题栏"
                                SettingSwitch {
                                    checked: dialog.preferences.immersiveCaption === true
                                    Accessible.name: "沉浸式标题栏"
                                    onToggled: dialog.preferences.immersiveCaption = checked
                                }
                            }
                            SettingRow {
                                label: "圆角档位"
                                SettingRange {
                                    identifier: "cornerRadius"
                                    label: "圆角档位"
                                    from: 8; to: 28; stepSize: 1
                                    value: dialog.preferences.cornerRadius
                                    units: " px"
                                    onMoved: dialog.preferences.cornerRadius = Math.round(value)
                                }
                            }
                            SettingRow {
                                label: "侧栏宽度"
                                SettingRange {
                                    identifier: "sidebarWidth"
                                    label: "侧栏宽度"
                                    from: 180; to: 280; stepSize: 2
                                    value: dialog.preferences.sidebarWidth
                                    units: " px"
                                    onMoved: dialog.preferences.sidebarWidth = Math.round(value)
                                }
                            }
                            SettingRow {
                                label: "玻璃不透明度"
                                SettingRange {
                                    identifier: "glassOpacity"
                                    label: "玻璃不透明度"
                                    from: 40; to: 96; stepSize: 1
                                    value: dialog.preferences.glassOpacity
                                    units: "%"
                                    onMoved: dialog.preferences.glassOpacity = Math.round(value)
                                }
                            }
                            SettingRow {
                                label: "界面字号缩放"
                                SettingRange {
                                    identifier: "fontScale"
                                    label: "界面字号缩放"
                                    from: 85; to: 125; stepSize: 1
                                    value: dialog.preferences.fontScale
                                    units: "%"
                                    onMoved: dialog.preferences.fontScale = Math.round(value)
                                }
                            }
                            SettingRow {
                                label: "紧凑曲目列表"
                                SettingSwitch {
                                    objectName: "settingsCompactDensity"
                                    checked: dialog.preferences.compactDensity
                                    Accessible.name: "紧凑曲目列表"
                                    onToggled: dialog.preferences.compactDensity = checked
                                }
                            }
                            SettingRow {
                                label: "窗口尺寸"
                                MuseaButton {
                                    text: "重置尺寸"
                                    onClicked: dialog.requestWindowReset()
                                }
                            }
                            SettingRow {
                                label: "减少动效"
                                SettingSwitch {
                                    checked: dialog.preferences.reduceMotion
                                    Accessible.name: "减少动效"
                                    onToggled: dialog.preferences.reduceMotion = checked
                                }
                            }
                        }
                        SettingCard {
                            visible: dialog.section === 2
                            SettingRow {
                                label: "显示沉浸页歌词"
                                divided: false
                                SettingSwitch {
                                    checked: dialog.preferences.lyricsVisible
                                    Accessible.name: "显示沉浸页歌词"
                                    onToggled: dialog.preferences.lyricsVisible = checked
                                }
                            }
                            SettingRow {
                                label: "歌词字号"
                                SettingChoice {
                                    model: ["较小", "标准", "较大"]
                                    currentIndex: dialog.preferences.lyricSizeIndex
                                    Accessible.name: "歌词字号"
                                    onActivated: index => dialog.preferences.lyricSizeIndex = index
                                }
                            }
                            SettingRow {
                                label: "歌词偏移（正值延后）"
                                SettingRange {
                                    identifier: "lyricOffsetMs"
                                    label: "歌词偏移（正值延后）"
                                    from: -5000; to: 5000; stepSize: 100
                                    value: dialog.preferences.lyricOffsetMs
                                    displayValue: (value > 0 ? "+" : "") + Math.round(value) + " ms"
                                    onMoved: dialog.preferences.lyricOffsetMs = Math.round(value)
                                }
                            }
                            SettingRow {
                                label: "恢复原始时间"
                                MuseaButton {
                                    objectName: "resetLyricOffset"
                                    text: "重置偏移"
                                    enabled: dialog.preferences.lyricOffsetMs !== 0
                                    onClicked: dialog.preferences.lyricOffsetMs = 0
                                }
                            }
                        }
                        SettingCard {
                            visible: dialog.section === 6
                            SettingRow {
                                divided: false
                                label: "当前版本 " + Qt.application.version
                                MuseaButton {
                                    readonly property string phase: dialog.updates?.phase ?? ""
                                    objectName: "checkForUpdates"
                                    visible: !!dialog.updates
                                    text: dialog.updates?.checking ? "正在检查…"
                                        : phase === "available" ? "立即更新"
                                        : phase === "downloading" ? "下载中 " + Math.floor(fillProgress * 100) + "%"
                                        : phase === "failed" ? "重试下载"
                                        : phase === "ready" ? (Qt.platform.os === "osx" ? "打开 DMG" : "立即安装")
                                        : phase === "installing" ? "安装中…"
                                        : "检查更新"
                                    emphasis: phase === "ready" || phase === "available" ? "primary" : "secondary"
                                    fillProgress: phase === "downloading" ? dialog.updates.progress : -1
                                    enabled: !!dialog.updates && !dialog.updates.checking
                                        && phase !== "downloading" && phase !== "installing"
                                    onClicked: {
                                        if (phase === "available" || phase === "failed")
                                            dialog.updates.download()
                                        else if (phase === "ready")
                                            dialog.updates.install()
                                        else
                                            dialog.updates.check()
                                    }
                                }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                Layout.leftMargin: 18
                                Layout.rightMargin: 18
                                Layout.bottomMargin: 8
                                visible: updateStatus.text.length > 0 || releaseLink.visible
                                Label {
                                    id: updateStatus
                                    Layout.fillWidth: true
                                    text: dialog.updates?.status ?? ""
                                    textFormat: Text.PlainText
                                    wrapMode: Text.Wrap
                                    color: theme.text2
                                }
                                MuseaButton {
                                    id: releaseLink
                                    objectName: "openUpdateRelease"
                                    visible: (dialog.updates?.releaseUrl.toString() ?? "").length > 0
                                    text: "打开下载页"
                                    onClicked: Qt.openUrlExternally(dialog.updates.releaseUrl)
                                }
                            }
                            Label {
                                objectName: "updateReleaseNotes"
                                Layout.fillWidth: true
                                Layout.leftMargin: 18
                                Layout.rightMargin: 18
                                Layout.bottomMargin: 12
                                text: dialog.updates?.releaseNotes ?? ""
                                visible: text.length > 0
                                textFormat: Text.PlainText
                                wrapMode: Text.Wrap
                                maximumLineCount: 3
                                elide: Text.ElideRight
                                color: theme.text2
                            }
                        }
                        Label {
                            visible: dialog.section === 6 && !!dialog.controller.databaseBackup
                            Layout.fillWidth: true
                            textFormat: Text.PlainText
                            wrapMode: Text.WrapAnywhere
                            color: theme.text2
                            text: "升级前备份：" + (dialog.controller.databaseBackup ?? "")
                        }
                        SettingCard {
                            visible: dialog.section === 3
                            Repeater {
                                model: dialog.sources
                                delegate: SettingRow {
                                    required property var modelData
                                    required property int index
                                    divided: index > 0
                                    label: modelData.name
                                    Label {
                                        Layout.maximumWidth: 250
                                        wrapMode: Text.Wrap
                                        color: theme.text2
                                        font.pixelSize: theme.caption
                                        text: !modelData.enabled ? "已停用" : modelData.notice ? "待接入" : modelData.signedIn ? (modelData.membership || "已登录") : "待登录"
                                    }
                                    SettingSwitch {
                                        checked: modelData.enabled
                                        Accessible.name: "启用" + modelData.name
                                        onToggled: dialog.controller.configureProvider(modelData.id, checked ? "on" : "off")
                                    }
                                }
                            }
                        }
                        SettingCard {
                            visible: dialog.section === 3
                            SettingRow {
                                label: "音乐现场 · 内置精品补充"
                                divided: false
                                SettingChoice {
                                    Layout.preferredWidth: 154
                                    model: ["少量补充", "仅候选不足时", "不使用"]
                                    currentIndex: Math.max(0, ["light","fallback","off"].indexOf(dialog.controller.curatedMode))
                                    onActivated: index => dialog.controller.configureProvider("curated", ["light","fallback","off"][index])
                                }
                            }
                        }
                        Label {
                            visible: dialog.section === 3
                            Layout.fillWidth: true
                            wrapMode: Text.Wrap
                            text: "少量补充时，每两批最多一条，排在第三位。停用音源会隐藏相关内容，保留本地歌单和收藏。"
                            color: theme.text2
                        }
                        RowLayout {
                            visible: dialog.section === 4
                            spacing: 14
                            AccountAvatar { accounts: dialog.accounts; Layout.preferredWidth: 70; Layout.preferredHeight: 70 }
                            Label {
                                textFormat: Text.PlainText
                                text: dialog.accounts.length ? (dialog.controller.displayName + "  ·  已登录 " + dialog.accounts.length + " 个平台") : "尚未登录"
                                font.weight: Font.DemiBold
                                color: theme.text1
                            }
                        }
                        SettingCard {
                            visible: dialog.section === 4
                            Repeater {
                                model: dialog.sources
                                delegate: SettingRow {
                                    id: accountRow
                                    required property var modelData
                                    required property int index
                                    divided: index > 0
                                    label: modelData.name
                                    SourceBadge { provider: accountRow.modelData.id }
                                    Button {
                                        flat: true
                                        Layout.maximumWidth: 220
                                        visible: accountRow.modelData.enabled && accountRow.modelData.signedIn
                                        text: (accountRow.modelData.nickname || "") + (accountRow.modelData.primary ? "  · 显示名" : "")
                                        onClicked: dialog.controller.configureProvider("nickname", accountRow.modelData.id)
                                    }
                                    MuseaButton {
                                        text: !accountRow.modelData.enabled ? "启用插件" : accountRow.modelData.notice ? "暂未接入" : accountRow.modelData.signedIn ? "退出登录" : "扫码登录"
                                        enabled: !accountRow.modelData.enabled || !accountRow.modelData.notice
                                        onClicked: {
                                            if (!accountRow.modelData.enabled) dialog.controller.configureProvider(accountRow.modelData.id, "on")
                                            else if (accountRow.modelData.signedIn) dialog.controller.signOut(accountRow.modelData.id)
                                            else dialog.requestAccount(accountRow.modelData.id)
                                        }
                                    }
                                }
                            }
                        }
                        SettingCard {
                            visible: dialog.section === 5
                            SettingRow {
                                label: "打开设置"
                                divided: false
                                Label {
                                    text: Qt.platform.os === "osx" ? "⌘ ," : "Ctrl + ,"
                                    color: theme.text2
                                }
                            }
                            SettingRow {
                                label: "搜索音乐"
                                Label { text: Qt.platform.os === "osx" ? "⌘ K" : "Ctrl + K"; color: theme.text2 }
                            }
                            SettingRow {
                                label: "关闭弹窗或退出沉浸页"
                                Label {
                                    text: "Esc"
                                    color: theme.text2
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
