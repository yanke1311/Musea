pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Item {
    id: catalog
    required property QtObject controller
    required property string section
    property string heading: "发现音乐"
    signal search(string name)
    readonly property bool charts: section === "rank"
    readonly property bool people: section === "creators"
    readonly property var active: controller.musicSources ?? []
    readonly property string activeKey: active.map(s => s.id).join(",")
    readonly property var snapshot: charts ? ({}) : (controller.cachedHome || {})
    // 账号确认前只读展示匹配本机凭证的快照，实际请求仍只使用已登录的平台。
    readonly property var sources: {
        if (charts || !Object.keys(snapshot).length) return active
        return (controller.providers || []).filter(row => row.enabled && row.id !== "bilibili" &&
            (active.some(s => s.id === row.id) || snapshot["daily:"+row.id] || snapshot["recommend:"+row.id]))
    }
    enabled: active.length > 0
    readonly property string sourceKey: sources.map(s => s.id).join(",")
    readonly property bool video: controller.biliActive === true
    property string filterId: ""
    readonly property string selected: section.startsWith("source:") ? section.slice(7)
        : charts && !filterId ? sources[0]?.id || "" : filterId
    readonly property var choices: charts ? sources : [{id:"",name:"综合推荐"}].concat(sources)
    property var jobs: ({})
    property var dataByKey: ({})
    property var errors: ({})
    property var detail: null
    property var chart: null
    property int heroIndex: 0
    property int dayOffset: 0
    property int listOffset: 0
    property int artistOffset: 0
    property bool ready: false
    property bool autoplay: false
    readonly property bool expanded: charts || !!detail
    readonly property int columns: width >= 900 ? 6 : width >= 680 ? 5 : 3
    function pending(kind) {
        return Object.keys(jobs).some(k => k.startsWith(kind+":") && (!selected || k.endsWith(":"+selected)))
    }
    readonly property bool dailyLoading: pending("daily") && !daily.length
    readonly property bool listLoading: pending("recommend") && !lists.length
    readonly property bool artistLoading: dailyLoading || pending("artists")
    readonly property bool songsLoading: expanded && !rows.length && (charts ? pending("charts") || pending("chart") : pending("playlist") || dailyLoading)
    readonly property var daily: merge("daily")
    readonly property var lists: merge("recommend")
    readonly property var hero: lists.length ? lists[heroIndex % lists.length] : daily[0] || null
    readonly property var boards: {
        const all = dataByKey["charts:"+selected] || []
        const hot = all.find(b => b.title.includes("热歌"))
        return hot ? [hot].concat(all.filter(b => b !== hot)) : all
    }
    readonly property var rows: charts ? dataByKey["chart:"+selected] || []
        : detail && detail.id ? dataByKey["playlist:"+detail.provider] || [] : daily
    readonly property var artists: merge("artists")
    implicitHeight: body.implicitHeight
    Theme { id: theme }
    function merge(kind) {
        const parts = sources.filter(s => !selected || s.id === selected).map(s => dataByKey[kind+":"+s.id] || snapshot[kind+":"+s.id] || [])
        if (!parts.length) return []
        const req = {kind, groups:parts}
        if (kind === "artists") Object.assign(req, {
            daily, columns, full:people, ups:video && !selected ? controller.artistRows || [] : []
        })
        return JSON.parse(controller.selectFeed(JSON.stringify(req))).rows
    }
    function batch(items, offset, count) {
        return items.slice(0, count).map((_, i) => items[(offset+i)%items.length])
    }
    function request(id,kind,key="") {
        const slot = kind+":"+id
        jobs = Object.assign({},jobs,{[slot]:controller.browseMusic(id,kind,key)})
        errors = Object.assign({},errors,{[slot]:""})
    }
    function openBoard(row) {
        chart = row
        dataByKey = Object.assign({},dataByKey,{["chart:"+selected]:[]})
        if (row) request(selected,"chart",row.id)
    }
    function openList(row,play=false) {
        if (!row) return
        if (row.key) {controller.playSongs([row]); return}
        autoplay = play
        detail = row
        dataByKey = Object.assign({},dataByKey,{["playlist:"+row.provider]:[]})
        request(row.provider,"playlist",row.id)
    }
    function refresh() {
        if (!ready) return
        jobs = ({}); errors = ({})
        if (charts) dataByKey = ({})
        chart = null; detail = null; autoplay = false
        if (!active.length || (!visible && charts)) return
        if (charts) {request(selected,"charts");return}
        for (const s of active) request(s.id,"daily")
        for (const s of active) request(s.id,"recommend")
    }
    function resetPage() {
        if (!ready) return
        heroIndex = dayOffset = listOffset = artistOffset = 0
        detail = null; autoplay = false
        if (charts || !Object.keys(dataByKey).length && !Object.keys(jobs).length) refresh()
    }
    Component.onCompleted: {ready=true;refresh()}
    readonly property bool playableOnly: controller.playableOnly ?? true
    onPlayableOnlyChanged: if (ready) {
        dataByKey = ({}); jobs = ({}); errors = ({})
        Qt.callLater(refresh)
    }
    onSourceKeyChanged: {filterId=""; if (charts) Qt.callLater(refresh)}
    onActiveKeyChanged: {
        if (!ready || charts) return
        const keep = map => {
            const result = {}
            for (const key of Object.keys(map)) if (active.some(s => key.endsWith(":"+s.id))) result[key] = map[key]
            return result
        }
        dataByKey = keep(dataByKey)
        jobs = keep(jobs)
        errors = keep(errors)
        if (detail && !active.some(s => s.id === detail.provider)) detail = null
        for (const s of active) for (const kind of ["daily","recommend"]) {
            const slot = kind+":"+s.id
            if (!jobs[slot] && !dataByKey[slot]) request(s.id,kind)
        }
    }
    onSelectedChanged: Qt.callLater(resetPage)
    onSectionChanged: if (ready) {filterId="";Qt.callLater(resetPage)}
    onVisibleChanged: if (visible && ready) Qt.callLater(resetPage)
    Connections {
        target: catalog.controller
        ignoreUnknownSignals: true
        function onCatalogReady(request,id,kind,rows,error) {
            const slot = kind+":"+id
            if (catalog.jobs[slot] !== request || (id === "bilibili" ? !catalog.video : !catalog.active.some(s => s.id === id))) return
            const pending = Object.assign({},catalog.jobs)
            delete pending[slot]
            catalog.jobs = pending
            catalog.errors = Object.assign({},catalog.errors,{[slot]:error})
            const home = ["daily","recommend","artists"].includes(kind)
            if (home && (error || (!rows.length && kind !== "daily"))) return
            catalog.dataByKey = Object.assign({},catalog.dataByKey,{[slot]:rows})
            if (home && catalog.controller.rememberHome) catalog.controller.rememberHome(id,kind,rows)
            if (kind === "daily") {
                const names = Array.from(new Set(rows.map(row => row.author.split(" / ")[0]).filter(Boolean)))
                catalog.request(id,"artists",JSON.stringify(names.slice(0,9)))
            }
            if (kind === "charts" && id === catalog.selected)
                catalog.openBoard(rows.find(r => r.title.includes("热歌")) || rows[0])
            if (kind === "playlist" && catalog.detail?.id && id === catalog.detail.provider && catalog.autoplay) {
                catalog.autoplay = false
                if (rows.length) catalog.controller.playSongs(rows)
            }
        }
    }
    component Title: Label {
        font.pixelSize: theme.title
        font.weight: Font.DemiBold
        color: theme.text1
        textFormat: Text.PlainText
        elide: Text.ElideRight
        Layout.fillWidth: true
    }
    component More: MuseaButton {
        emphasis: "quiet"
        text: "换一批"
        horizontalPadding: 8
    }
    component Song: ItemDelegate {
        id: song
        enabled: catalog.active.some(s => s.id === modelData.provider)
        required property var modelData
        required property int index
        width: ListView.view ? ListView.view.width : 200
        implicitHeight: 62
        padding: 4
        onClicked: catalog.controller.playSongs([modelData])
        background: Rectangle {color: song.hovered ? theme.bgHover : "transparent";radius: theme.radiusCover}
        contentItem: RowLayout {
            spacing: 12
            Label {
                visible: catalog.charts
                text: String(song.modelData.rank || song.index+1).padStart(2,"0")
                color: song.index<3 ? theme.accentDeep : theme.text2
                font.weight: Font.DemiBold
                Layout.preferredWidth: 28
            }
            CoverArtwork { Layout.preferredWidth: 48; Layout.preferredHeight: 48; source: song.modelData.cover || "" }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 5
                Title { text: song.modelData.title; font.pixelSize: theme.body }
                Title { text: song.modelData.author; font.pixelSize: theme.caption; color: theme.text2; font.weight: Font.Normal }
            }
            SourceBadge { provider: song.modelData.provider; Layout.preferredWidth: 17; Layout.preferredHeight: 17 }
            HeartButton {
                marked: (catalog.controller.favoriteIds || []).includes(song.modelData.key)
                onClicked: catalog.controller.toggleTrackFavorite(song.modelData.key,song.modelData.title,song.modelData.author,song.modelData.originalCover || song.modelData.cover)
            }
        }
    }
    ColumnLayout {
        id: body
        x: catalog.charts ? 28 : 0
        y: catalog.charts ? 14 : 0
        width: catalog.width - 2*x
        height: catalog.charts ? catalog.height - y - 12 : implicitHeight
        spacing: 18
        RowLayout {
            Layout.fillWidth: true
            More { visible: !!catalog.detail; text: "返回"; onClicked: { catalog.detail=null; catalog.autoplay=false } }
            Title {
                objectName: "catalogHeading"
                text: catalog.detail?.title || (catalog.charts ? "排行榜" : catalog.heading)
                font.pixelSize: body.width < 650 ? 25 : 32
                font.weight: Font.Bold
            }
            Rectangle {
                visible: !catalog.detail && catalog.sources.length>1 && !catalog.section.startsWith("source:")
                color: theme.surfaceSoft
                radius: 15
                implicitWidth: chips.width+8
                implicitHeight: 38
                Rectangle {
                    readonly property Item chip: chipItems.count ? chipItems.itemAt(Math.max(0,catalog.choices.findIndex(s => s.id === catalog.selected))) : null
                    x: 4 + (chip?.x || 0); y: 4; width: chip?.width || 0; height: 30
                    radius: 11; color: theme.bgContent
                    Behavior on x { NumberAnimation {duration: 175; easing.type: Easing.OutCubic} }
                    Behavior on width { NumberAnimation {duration: 175; easing.type: Easing.OutCubic} }
                }
                Row {
                    id: chips
                    x: 4; y: 4
                    Repeater {
                        id: chipItems
                        model: catalog.choices
                        delegate: ItemDelegate {
                            id: chip
                            required property var modelData
                            height: 30; horizontalPadding: 12; verticalPadding: 0
                            background: Item {}
                            onClicked: catalog.filterId = modelData.id
                            contentItem: RowLayout {
                                spacing: 6
                                SourceBadge { visible: !!chip.modelData.id; provider: chip.modelData.id; Layout.preferredWidth: 16; Layout.preferredHeight: 16 }
                                Label {text:chip.modelData.name; color:chip.modelData.id===catalog.selected ? theme.accentDeep : theme.text1; font.pixelSize:13; font.weight:Font.Medium}
                            }
                        }
                    }
                }
            }
        }
        Label {
            Layout.fillWidth: true
            color: theme.text2
            visible: !!text
            wrapMode: Text.Wrap
            text: {
                const issues = Object.keys(catalog.errors).filter(k => catalog.errors[k] && !k.startsWith("live:") && !k.startsWith("artists:") && (!catalog.selected || k.endsWith(":"+catalog.selected)))
                if (issues.length && (catalog.expanded || !(catalog.daily.length || catalog.lists.length))) return issues.map(k => catalog.errors[k]).join("  ")
                if (catalog.expanded ? catalog.rows.length : catalog.daily.length || catalog.lists.length) return ""
                return Object.keys(catalog.jobs).length ? "" : "暂无可用内容"
            }
        }
        More {
            visible: !Object.keys(catalog.jobs).length && Object.keys(catalog.errors).some(k => catalog.errors[k] && (!catalog.selected || k.endsWith(":"+catalog.selected)))
            text: "重新加载"
            onClicked: {
                if (catalog.detail?.id) catalog.openList(catalog.detail)
                else if (catalog.charts && catalog.chart) catalog.openBoard(catalog.chart)
                else catalog.refresh()
            }
        }
        GridLayout {
            visible: !catalog.expanded && !catalog.people && (!!catalog.hero || catalog.listLoading || catalog.dailyLoading)
            Layout.fillWidth: true
            columns: body.width >= 720 ? 2 : 1
            columnSpacing: 28
            rowSpacing: 16
            Item {
                id: feature
                objectName: "recommendHero"
                Layout.fillWidth: true
                Layout.preferredWidth: 590
                Layout.minimumWidth: 1
                Layout.preferredHeight: 292
                Skeleton { anchors.fill: parent; radius: theme.radiusCard; visible: catalog.listLoading || !catalog.hero; z: 2 }
                CoverArtwork { visible: !catalog.listLoading && !!catalog.hero; anchors.fill: parent; source: catalog.hero?.cover || ""; radius: theme.radiusCard; decodeWidth: 1000 }
                Rectangle {
                    anchors.fill: parent
                    visible: !catalog.listLoading && !!catalog.hero
                    radius: theme.radiusCard
                    gradient: Gradient {
                        orientation: Gradient.Horizontal
                        GradientStop {position:0;color:"#c013272b"}
                        GradientStop {position:1;color:"#25111e25"}
                    }
                }
                ColumnLayout {
                    anchors.fill: parent
                    visible: !catalog.listLoading && !!catalog.hero
                    anchors.margins: feature.width<420 ? 20 : 30
                    spacing: 12
                    Label {text:"今日精选";color:"white";font.weight:Font.DemiBold;font.letterSpacing:2}
                    Title {
                        text: catalog.hero?.title || ""
                        color: "white"; font.pixelSize: Math.max(23,Math.min(38,feature.width/15))
                        wrapMode: Text.WrapAnywhere; maximumLineCount: 2; font.weight: Font.Bold
                    }
                    RowLayout {
                        SourceBadge {provider: catalog.hero?.provider || "";Layout.preferredWidth: 17;Layout.preferredHeight:17}
                        Label {text: catalog.hero?.provider === "netease" ? "网易云音乐" : "QQ 音乐";color:"white"}
                    }
                    Item {Layout.fillHeight:true}
                    RowLayout {
                        MuseaButton {
                            enabled: catalog.active.some(s => s.id === catalog.hero?.provider)
                            text: catalog.hero?.key ? "立即播放" : "播放歌单"
                            emphasis: "primary"
                            onClicked: catalog.openList(catalog.hero,true)
                        }
                        Item { Layout.fillWidth: true }
                        Repeater {
                            model: Math.min(5,catalog.lists.length)
                            delegate: ItemDelegate {
                                required property int index
                                width: 18; height: 30
                                background: Item {}
                                Rectangle {anchors.centerIn: parent; height: 6;radius: 3;width: parent.index === catalog.heroIndex ? 15 : 6;color:"white";opacity:parent.index===catalog.heroIndex ? 1:0.6}
                                onClicked: catalog.heroIndex = index
                            }
                        }
                    }
                }
            }
            ColumnLayout {
                visible: catalog.daily.length > 0 || catalog.dailyLoading
                Layout.preferredWidth: 345
                Layout.minimumWidth: 240
                Layout.fillWidth: true
                Layout.alignment: Qt.AlignTop
                spacing: 2
                RowLayout {
                    Title { text: "每日推荐  ›"; MouseArea {anchors.fill:parent;cursorShape:Qt.PointingHandCursor;onClicked:catalog.detail={title:"每日推荐"}} }
                    More { enabled: !catalog.dailyLoading; onClicked: catalog.dayOffset += 4 }
                }
                SkeletonRows { visible: catalog.dailyLoading; Layout.fillWidth: true; count: 4 }
                Repeater {
                    model: catalog.batch(catalog.daily,catalog.dayOffset,4)
                    delegate: Song { Layout.fillWidth: true; Layout.preferredHeight: 62 }
                }
            }
        }
        RowLayout {
            visible: !catalog.expanded && !catalog.people && (catalog.lists.length > 0 || catalog.listLoading)
            Title {text:"为你推荐的歌单"}
            More {
                enabled: !catalog.pending("recommend")
                onClicked: {
                    if (catalog.lists.length>catalog.columns+1) catalog.listOffset+=catalog.columns
                    else for (const s of catalog.sources) if (!catalog.selected || s.id===catalog.selected) catalog.request(s.id,"recommend")
                }
            }
        }
        Row {
            visible: !catalog.expanded && !catalog.people && catalog.listLoading
            spacing: 16
            Layout.fillWidth: true
            Repeater {
                model: catalog.columns
                SkeletonRows {
                    width: Math.max(1,(body.width-(catalog.columns-1)*16)/catalog.columns)
                    imageHeight: width
                    count: 1
                    kind: "card"
                }
            }
        }
        Row {
            id: cards
            visible: !catalog.expanded && !catalog.people && catalog.lists.length > 0
            Layout.fillWidth: true
            spacing: 16
            Repeater {
                model: catalog.batch(catalog.lists.filter(p => catalog.lists.length <= catalog.columns || p.id !== catalog.hero?.id || p.provider !== catalog.hero?.provider),catalog.listOffset,catalog.columns)
                delegate: ItemDelegate {
                    id: card
                    enabled: catalog.active.some(s => s.id === modelData.provider)
                    required property var modelData
                    objectName: "playlistCover"
                    width: Math.max(1,(body.width-(catalog.columns-1)*cards.spacing)/catalog.columns)
                    height: width+54
                    background: Item {}
                    padding: 0
                    onClicked: catalog.openList(modelData)
                    contentItem: Column {
                        spacing: 7
                        CoverArtwork { width: card.width; height: width; source:card.modelData.cover }
                        Label {width:card.width; text:card.modelData.title;elide:Text.ElideRight;textFormat:Text.PlainText;color:card.hovered?theme.accentDeep:theme.text1;font.weight:Font.DemiBold}
                        Row {
                            spacing: 5
                            SourceBadge {provider:card.modelData.provider;width:15;height:15}
                            Label {text:card.modelData.provider==="netease"?"网易云音乐":"QQ 音乐";color:theme.text2;font.pixelSize:theme.caption}
                        }
                    }
                }
            }
        }
        RowLayout {
            visible: !catalog.expanded && (catalog.artists.length>0 || catalog.artistLoading) && !catalog.people
            Title {text:catalog.video && !catalog.selected ? "艺人与 UP 主" : "推荐艺人"}
            More { onClicked: catalog.artistOffset+=catalog.columns }
        }
        Grid {
            visible: !catalog.expanded && catalog.artistLoading && !catalog.artists.length
            Layout.fillWidth: true
            columns: catalog.columns; columnSpacing: 16; rowSpacing: 24
            Repeater {
                model: catalog.columns*(catalog.people ? 3 : 1)
                Column {
                    spacing: 12
                    width: Math.max(1,(body.width-(catalog.columns-1)*16)/catalog.columns)
                    Skeleton { anchors.horizontalCenter: parent.horizontalCenter; width: Math.min(124,parent.width*0.79); height: width; radius: width/2 }
                    Skeleton { anchors.horizontalCenter: parent.horizontalCenter; width: parent.width*0.52; height: 12 }
                }
            }
        }
        Grid {
            visible: !catalog.expanded && catalog.artists.length>0
            Layout.fillWidth: true
            columns: catalog.columns; columnSpacing: 16; rowSpacing: 24
            Repeater {
                model: catalog.people ? catalog.artists : catalog.batch(catalog.artists,catalog.artistOffset,catalog.columns)
                delegate: ItemDelegate {
                    id: artist
                    required property var modelData
                    width: Math.max(1,(body.width-(catalog.columns-1)*16)/catalog.columns)
                    height: Math.min(124,width*0.79)+54
                    padding: 0; background: Item {}
                    onClicked: catalog.search(modelData.title)
                    contentItem: Column {
                        spacing: 7
                        Item {
                            width: artist.width; height: artist.height-54
                            Rectangle {
                                anchors.horizontalCenter: parent.horizontalCenter
                                width: parent.height; height: width; radius: width/2
                                color: theme.hueFor(artist.modelData.title).tint
                                Skeleton { id: waitingFace; anchors.fill: parent; radius: width/2; visible: (!artist.modelData.cover && catalog.artistLoading) || face.status === Image.Loading }
                                Label {visible: !waitingFace.visible && face.status !== Image.Ready; anchors.centerIn:parent;text:artist.modelData.title.slice(0,1);color:theme.hueFor(artist.modelData.title).deep;font.pixelSize:parent.width/3}
                                CoverArtwork {id:face; anchors.fill:parent;radius:width/2;source:artist.modelData.cover || "";opacity:status===Image.Ready ? 1 : 0}
                                SourceBadge {anchors.right:parent.right;anchors.bottom:parent.bottom;provider:artist.modelData.provider}
                            }
                        }
                        Label {width:artist.width;horizontalAlignment:Text.AlignHCenter;text:artist.modelData.title;textFormat:Text.PlainText;elide:Text.ElideRight;color:artist.hovered?theme.accentDeep:theme.text1;font.weight:Font.DemiBold}
                        Label {width:artist.width;horizontalAlignment:Text.AlignHCenter;text:artist.modelData.author;color:theme.text2;font.pixelSize:theme.caption}
                    }
                }
            }
        }
        Skeleton { visible: catalog.charts && !catalog.chart && catalog.songsLoading; Layout.fillWidth: true; Layout.preferredHeight: 118; radius: theme.radiusCard }
        Rectangle {
            visible: catalog.charts && !!catalog.chart
            Layout.fillWidth: true
            implicitHeight: 118;radius: theme.radiusCard;color:theme.accentSoft
            RowLayout {
                anchors.fill:parent;anchors.margins:16;spacing:16
                CoverArtwork {source:catalog.chart?.cover || "";Layout.preferredWidth:86;Layout.preferredHeight:86}
                ColumnLayout {
                    Layout.fillWidth: true
                    Title {text:catalog.chart?.title || "";font.pixelSize:24}
                    Label {text:catalog.selected==="netease"?"网易云音乐":"QQ 音乐";color:theme.text2}
                }
                MuseaButton {text:"播放全部";emphasis:"primary";enabled:catalog.rows.length>0;onClicked:catalog.controller.playSongs(catalog.rows)}
            }
        }
        ListView {
            visible: catalog.charts && count>0
            Layout.fillWidth:true; Layout.preferredHeight:38
            orientation: ListView.Horizontal
            clip:true;spacing:8
            model: catalog.boards
            currentIndex: catalog.boards.findIndex(b => b.id === catalog.chart?.id)
            delegate: More {
                required property var modelData
                text: modelData.title
                emphasis: catalog.chart?.id===modelData.id ? "secondary":"quiet"
                onClicked: catalog.openBoard(modelData)
            }
        }
        RowLayout {
            visible: !!catalog.detail && !catalog.charts
            MuseaButton {objectName:"playCatalog"; text:"播放全部";emphasis:"primary";enabled:catalog.rows.length>0;onClicked:catalog.controller.playSongs(catalog.rows)}
            Label {text:catalog.rows.length+" 首";color:theme.text2}
        }
        ListView {
            id: songs
            SkeletonRows { anchors.fill: parent; visible: catalog.songsLoading; count: 10 }
            objectName: "catalogSongs"
            visible: catalog.expanded
            Layout.fillWidth: true
            Layout.fillHeight: catalog.charts
            Layout.preferredHeight: catalog.charts ? 1 : catalog.songsLoading ? 496 : Math.min(520,count*62)
            clip:true
            model: catalog.expanded ? catalog.rows : []
            onCountChanged: if (count) Qt.callLater(function() {
                if (songs.count) songs.positionViewAtBeginning()
            })
            delegate: Song {}
            ScrollBar.vertical: MuseaScrollBar {}
        }
    }
}
