import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Layouts

Item {
    id: searchPage
    signal showParts(string bvid, string title, Item source)
    signal scopeSelected()
    signal trySearch(string keyword)
    signal historyUpdated(var terms)
    Theme { id: theme }
    required property QtObject controller
    readonly property bool connected: (controller.activeAccounts ?? []).length > 0 || controller.biliActive === true
    property string scope: ""
    readonly property var sources: controller.activeAccounts ?? []
    onSourcesChanged: if (!sources.some(s => s.id === scope)) scope = ""
    readonly property bool loading: connected && !blankQuery && controller.searchBusy
    property bool blankQuery: false
    property var recentSearches: []
    readonly property var suggestions: {
        if (!connected || !blankQuery || (scope && scope !== "bilibili")) return []
        const result = []
        const rows = controller.biliActive ? controller.discoveryRows : []
        for (let i = 0; i < rows.length && result.length < 8; ++i) {
            const keyword = (rows[i].author || "").trim()
            if (keyword && result.indexOf(keyword) === -1)
                result.push(keyword)
        }
        return result
    }

    function recordSearch(text) {
        const keyword = text.trim()
        if (!keyword) return
        historyUpdated([keyword].concat(recentSearches.filter(term => term !== keyword)).slice(0, 8))
    }

    component SectionHeading: Label {
        font.pixelSize: theme.title
        font.weight: Font.DemiBold
        color: theme.text1
    }

    Rectangle { anchors.fill: parent; color: theme.bgContent }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 0
        spacing: 0
        RowLayout {
            visible: searchPage.sources.length > 1
            Layout.leftMargin: 32
            Layout.topMargin: 10
            Repeater {
                model: [{id:"",name:"全部音源"}].concat(searchPage.sources)
                delegate: MuseaButton {
                    required property var modelData
                    text: modelData.name
                    emphasis: searchPage.scope === modelData.id ? "primary" : "secondary"
                    onClicked: {
                        if (searchPage.scope === modelData.id) return
                        searchPage.scope = modelData.id
                        searchPage.scopeSelected()
                    }
                }
            }
        }
        Label {
            Layout.fillWidth: true
            visible: !searchPage.loading && !searchPage.blankQuery && text.length > 0
            wrapMode: Text.Wrap
            lineHeight: theme.leading
            lineHeightMode: Text.ProportionalHeight
            color: searchPage.controller.searchError.length > 0 ? theme.danger : theme.text2
            text: searchPage.controller.searchError ||
                  (searchPage.controller.searchPage === 0 ? "在顶部搜索框输入歌名、歌手或 UP 主。" :
                    (results.count === 0 ? "没有找到匹配的内容，换个关键词试试。" : ""))
            textFormat: Text.PlainText
            Layout.topMargin: 24
            Layout.leftMargin: 32
            Layout.rightMargin: 32
        }

        SkeletonRows {
            visible: searchPage.loading
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 32
            kind: "search"
            count: 10
        }
        ListView {
            id: results
            visible: !searchPage.loading
            objectName: "searchEntries"
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.topMargin: 12
            model: {
                if (!searchPage.connected) return []
                const rows = searchPage.blankQuery ? (searchPage.controller.biliActive ? searchPage.controller.discoveryRows.slice(0,6) : []) : searchPage.controller.searchRows
                return rows.filter(item => (!searchPage.scope || searchPage.scope === (item.provider || "bilibili"))
                    && (item.provider ? searchPage.sources.some(s => s.id === item.provider) : searchPage.controller.biliActive))
            }
            header: ColumnLayout {
                width: results.width - 64
                x: 32
                visible: searchPage.connected && searchPage.blankQuery
                height: visible ? implicitHeight : 0
                spacing: 12

                RowLayout {
                    Layout.fillWidth: true
                    SectionHeading { text: "搜索历史"; Layout.fillWidth: true }
                    MuseaButton {
                        objectName: "clearRecentSearches"
                        text: "清空历史"
                        enabled: searchPage.recentSearches.length > 0
                        onClicked: searchPage.historyUpdated([])
                    }
                }
                Label {
                    visible: searchPage.recentSearches.length === 0
                    text: "暂无搜索历史"
                    color: theme.text2
                }
                Flow {
                    Layout.fillWidth: true
                    Layout.preferredHeight: childrenRect.height
                    visible: searchPage.recentSearches.length > 0
                    spacing: 8
                    Repeater {
                        model: searchPage.recentSearches
                        MuseaButton {
                            required property string modelData
                            implicitHeight: 32
                            text: modelData
                            enabled: !searchPage.controller.searchBusy
                            onClicked: searchPage.trySearch(modelData)
                        }
                    }
                }

                SectionHeading {
                    Layout.topMargin: 8
                    visible: searchPage.suggestions.length > 0
                    text: "精选搜索"
                }
                Flow {
                    Layout.fillWidth: true
                    Layout.preferredHeight: childrenRect.height
                    visible: searchPage.suggestions.length > 0
                    spacing: 8
                    Repeater {
                        model: searchPage.suggestions
                        MuseaButton {
                            required property string modelData
                            objectName: "suggestedSearch"
                            implicitHeight: 32
                            text: modelData
                            enabled: !searchPage.controller.searchBusy
                            onClicked: searchPage.trySearch(modelData)
                        }
                    }
                }
                SectionHeading { Layout.topMargin: 8; text: "随便听听" }
                SkeletonRows { Layout.fillWidth: true; kind: "search"; visible: searchPage.blankQuery && !results.count && searchPage.controller.discoveryBusy }
                Label {
                    Layout.fillWidth: true
                    Layout.bottomMargin: 12
                    visible: searchPage.blankQuery && results.count === 0 && !searchPage.controller.discoveryBusy
                    text: "暂无音乐精选，可以在顶部搜索歌曲。"
                    color: theme.text2
                    wrapMode: Text.Wrap
                }
            }
            clip: true
            ScrollBar.vertical: MuseaScrollBar {}
            onModelChanged: positionViewAtBeginning()
            delegate: ItemDelegate {
                id: row
                required property var modelData
                x: 18
                width: results.width - 36
                height: theme.compactDensity ? 60 : 68
                leftPadding: 12
                rightPadding: 12
                enabled: !searchPage.controller.busy
                readonly property bool video: !modelData.provider || modelData.provider === "bilibili"
                Accessible.name: "播放 " + modelData.title
                onClicked: video ? searchPage.controller.playResult(modelData.bvid) : searchPage.controller.playSongs([modelData])
                background: Rectangle {
                    radius: theme.radiusCover
                    color: row.pressed ? theme.bgPressed : row.hovered || more.opened ? theme.bgHover : "transparent"
                    border.width: row.visualFocus ? 1 : 0
                    border.color: theme.accentDeep
                }
                contentItem: RowLayout {
                    spacing: 12
                    CoverArtwork {
                        Layout.preferredWidth: 80
                        Layout.preferredHeight: 45
                        radius: theme.radiusCover
                        source: row.modelData.cover || ""
                        decodeWidth: 160
                        Rectangle {
                            anchors.centerIn: parent
                            width: 27
                            height: 27
                            radius: width / 2
                            visible: row.hovered || row.visualFocus
                            color: Qt.alpha(theme.text1, 0.78)
                            LineIcon { anchors.centerIn: parent; name: "play"; color: "white"; width: 17; height: 17 }
                        }
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Label {
                            Layout.fillWidth: true
                            text: row.modelData.title
                            font.weight: Font.Medium
                            font.pixelSize: theme.body
                            elide: Text.ElideRight
                            color: theme.text1
                            textFormat: Text.PlainText
                            ToolTip.text: text
                            ToolTip.visible: row.hovered && truncated && !more.opened
                            ToolTip.delay: 500
                        }
                        Label {
                            Layout.fillWidth: true
                            text: row.modelData.author
                            font.pixelSize: theme.caption
                            elide: Text.ElideRight
                            color: theme.text2
                            textFormat: Text.PlainText
                        }
                    }
                    SourceBadge { visible: !!row.modelData.provider; provider: row.modelData.provider || "" }

                    Label { text: row.modelData.duration; font.family: theme.numericFont; textFormat: Text.PlainText; color: theme.text2; font.pixelSize: theme.caption }
                    ToolButton {
                        id: actions
                        visible: row.video
                        objectName: "searchRowActions"
                        Layout.preferredWidth: 34
                        Layout.preferredHeight: 34
                        padding: 0
                        Accessible.name: "搜索结果操作：" + row.modelData.title
                        ToolTip.visible: hovered && !more.opened
                        ToolTip.text: "更多操作"
                        ToolTip.delay: 500
                        contentItem: Item { LineIcon { anchors.centerIn: parent; name: "more"; color: theme.text2 } }
                        background: Rectangle {
                            radius: width / 2
                            color: actions.hovered || more.opened ? theme.bgHover : "transparent"
                            border.width: actions.visualFocus ? 1 : 0
                            border.color: theme.accentDeep
                        }
                        onClicked: more.open()
                        MuseaMenu {
                            id: more
                            x: actions.width - width
                            y: actions.height
                            MuseaMenuItem {
                                objectName: "searchInspectParts"
                                text: "查看选集"
                                onTriggered: searchPage.showParts(row.modelData.bvid, row.modelData.title, actions)
                            }
                            MuseaMenuItem {
                                objectName: "searchEnqueue"
                                text: "加入队列"
                                onTriggered: searchPage.controller.enqueueVideo(row.modelData.bvid)
                            }
                        }
                    }
                }
            }
        }

        RowLayout {
            Layout.alignment: Qt.AlignRight
            Layout.rightMargin: 32
            Layout.bottomMargin: 12
            Layout.fillWidth: true
            visible: !searchPage.blankQuery && searchPage.controller.searchPage > 0
            MuseaButton {
                text: "上一页"
                enabled: !searchPage.controller.searchBusy && searchPage.controller.searchPage > 1
                onClicked: searchPage.controller.searchOffset(-1)
            }
            Label { text: "第 " + searchPage.controller.searchPage + " 页"; color: theme.text2 }
            MuseaButton {
                text: "下一页"
                enabled: !searchPage.controller.searchBusy && searchPage.controller.searchHasMore
                onClicked: searchPage.controller.searchOffset(1)
            }
        }
    }
}
