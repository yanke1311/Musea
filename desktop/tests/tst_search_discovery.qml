import QtQuick
import QtTest
import "../qml" as Musea

Item {
    width: 620
    height: 520

    QtObject {
        id: backend
        property var musicSources: []
        property var providers: []
        property var cachedHome: ({})
        property int requests: 0
        property var songs: []
        function playSongs(rows) { songs = rows }
        function selectFeed(json) { return JSON.stringify({rows:JSON.parse(json).groups.reduce((a,b)=>a.concat(b),[])}) }
        function browseMusic(id, kind, key) { return ++requests }
        signal catalogReady(int request, string id, string kind, var rows, string error)
        property bool biliActive: true
        property var discoveryRows: Array.from({ length: 9 }, (_, index) => ({
            bvid: "discovery" + index, title: "精选 " + index, author: "作者 " + Math.floor(index / 2), duration: "3:35"
        }))
        property bool discoveryBusy: false
        property bool busy: false
        property bool searchBusy: false
        property string searchError: ""
        property int searchPage: 1
        property bool searchHasMore: true
        property var searchRows: [{ bvid: "result", title: "结果", author: "歌手", duration: "4:22" }]
        property string played: ""
        function playResult(bvid) { played = bvid }
    }

    Component {
        id: fixture
        Musea.SearchPage {
            width: 620
            height: 520
            controller: backend
            blankQuery: true
            onHistoryUpdated: terms => recentSearches = terms
        }
    }
    Component {
        id: catalogFixture
        Musea.MusicCatalog {
            width: 620
            height: 440
            controller: backend
            section: "home"
        }
    }
    Component { id: shimmerFixture; Musea.Skeleton { width: 160; height: 90 } }
    SignalSpy { id: request; signalName: "trySearch" }

    TestCase {
        name: "SearchDiscovery"
        when: windowShown

        function test_discovery_and_results_use_real_rows() {
            const page = createTemporaryObject(fixture, parent)
            verify(page)
            const list = findChild(page, "searchEntries")
            compare(list.count, 6)
            compare(page.suggestions.length, 5)
            const chip = findChild(page, "suggestedSearch")
            request.target = page
            mouseClick(chip)
            compare(request.count, 1)
            compare(request.signalArguments[0][0], chip.text)
            tryVerify(() => list.itemAtIndex(0) !== null)
            const row = list.itemAtIndex(0)
            mouseClick(row, 20, 20)
            compare(backend.played, "discovery0")
            page.blankQuery = false
            compare(list.count, 1)
            tryCompare(list.headerItem, "height", 0)
            compare(list.model[0].bvid, "result")
            page.blankQuery = true
            compare(list.count, 6)
        }

        function test_signed_out_hides_cached_results_and_suggestions() {
            const page = createTemporaryObject(fixture, parent)
            const list = findChild(page, "searchEntries")
            try {
                backend.biliActive = false
                compare(list.count, 0)
                compare(page.suggestions.length, 0)
                page.blankQuery = false
                compare(list.count, 0)
            } finally {
                backend.biliActive = true
            }
        }

        function test_snapshot_precedes_network_and_survives_failed_refresh() {
            const source = {id:"qqmusic",name:"QQ 音乐",enabled:true}
            const row = {provider:"qqmusic",id:"1",title:"上次日推",author:"歌手",key:"qqmusic:1",cover:""}
            backend.requests = 0
            backend.providers = [source]
            backend.cachedHome = {"daily:qqmusic":[row], "recommend:qqmusic":[Object.assign({},row,{title:"上次歌单",key:""})]}
            const page = createTemporaryObject(catalogFixture,parent)
            try {
                compare(page.daily[0].title,"上次日推")
                compare(page.hero.title,"上次歌单")
                compare(backend.requests,0)
                verify(!page.enabled)
                backend.musicSources = [source]
                tryVerify(() => !!page.jobs["daily:qqmusic"])
                verify(!page.dailyLoading && !page.listLoading)
                backend.catalogReady(page.jobs["daily:qqmusic"],"qqmusic","daily",[],"网络暂不可用")
                compare(page.daily[0].title,"上次日推")
                page.refresh()
                compare(page.hero.title,"上次歌单")
                backend.catalogReady(page.jobs["daily:qqmusic"],"qqmusic","daily",[Object.assign({},row,{title:"今天日推"})],"")
                compare(page.daily[0].title,"今天日推")
                compare(page.hero.title,"上次歌单")
                backend.musicSources=[]
                backend.providers=[Object.assign({},source,{enabled:false})]
                compare(page.daily.length,0)
            } finally {
                backend.musicSources=[]
                backend.providers=[]
                backend.cachedHome=({})
            }
        }

        function test_home_switch_keeps_daily_and_playlist_covers_inside_the_feed() {
            const page = createTemporaryObject(catalogFixture, parent, {width:976})
            backend.musicSources = [{id:"qqmusic",name:"QQ 音乐"}, {id:"netease",name:"网易云音乐"}]
            try {
                tryVerify(() => !!page.jobs["recommend:netease"])
                for (const source of backend.musicSources) {
                    const rows = Array.from({length:6},(_,i) => ({provider:source.id,id:""+i,title:"歌单"+i,author:"歌手",cover:""}))
                    backend.catalogReady(page.jobs["daily:"+source.id],source.id,"daily",rows.map(row => Object.assign({},row,{key:source.id+":"+row.id})),"")
                    backend.catalogReady(page.jobs["recommend:"+source.id],source.id,"recommend",rows,"")
                }
                for (const id of ["","qqmusic","netease",""]) {
                    page.filterId=id
                    wait(30)
                    const hero=findChild(page,"recommendHero")
                    const cover=findChild(page,"playlistCover")
                    verify(!!hero && !!cover)
                    verify(hero.mapToItem(page,0,0).y < 100)
                    verify(cover.mapToItem(page,0,cover.height).y <= page.implicitHeight)
                    compare(page.daily.length,id ? 6 : 12)
                    verify(!id || page.lists.every(r => r.provider === id))
                }
            } finally {backend.musicSources=[]}
        }

        function test_catalog_charts_start_at_top_after_switch() {
            const page = createTemporaryObject(catalogFixture, parent, {section:"rank", width:960, height:600})
            const sourceList = [{id:"qqmusic",name:"QQ 音乐"}, {id:"netease",name:"网易云音乐"}]
            backend.musicSources = sourceList
            try {
                for (const source of sourceList) {
                    page.filterId = source.id
                    tryVerify(() => !!page.jobs["charts:"+source.id])
                    backend.catalogReady(page.jobs["charts:"+source.id],source.id,"charts",
                        [{title:"热歌榜",provider:source.id,id:"1",cover:""}],"")
                    const songs = Array.from({length:80},(_,i) => ({title:"曲目"+i,author:"歌手",key:source.id+":"+i,id:""+i,provider:source.id,cover:""}))
                    backend.catalogReady(page.jobs["chart:"+source.id],source.id,"chart",songs,"")
                    const view = findChild(page,"catalogSongs")
                    tryVerify(() => view.height > 150 && view.itemAtIndex(0) !== null)
                    compare(view.itemAtIndex(0).y-view.contentY,0)
                    view.positionViewAtEnd()
                }
            } finally {backend.musicSources=[]}
        }

        function test_skeleton_delay_and_reduced_motion() {
            const block = createTemporaryObject(shimmerFixture,parent)
            const original = Musea.ThemePalette.reduceMotion
            try {
                verify(!block.shown)
                Musea.ThemePalette.reduceMotion = true
                tryVerify(() => block.shown && block.opacity===1)
                verify(!Musea.ThemePalette.wave.running)
                Musea.ThemePalette.reduceMotion = false
                tryVerify(() => Musea.ThemePalette.wave.running)
                block.visible = false
                verify(!block.shown)
            } finally { Musea.ThemePalette.reduceMotion=original }
        }

        function test_catalog_logout_discards_late_results() {
            backend.requests = 0
            const page = createTemporaryObject(catalogFixture, parent)
            compare(backend.requests, 0)
            backend.musicSources = [{id:"netease", name:"网易云音乐"}]
            tryVerify(() => !!page.jobs["daily:netease"])
            const rows = [{provider:"netease", id:"1", key:"netease:1", title:"测试", author:"测试", cover:""}]
            backend.catalogReady(page.jobs["daily:netease"], "netease", "daily", rows, "")
            compare(page.rows.length, 1)
            page.refresh()
            const playlist = rows.concat([{provider:"netease", id:"2", key:"netease:2", title:"测试二", author:"测试", cover:""}])
            backend.catalogReady(page.jobs["daily:netease"], "netease", "daily", playlist, "")
            page.detail = {title: "每日推荐"}
            const play = findChild(page, "playCatalog")
            tryVerify(() => play.visible && play.enabled)
            mouseClick(play)
            compare(backend.songs.length, 2)
            compare(backend.songs[1].key, "netease:2")
            page.refresh()
            const late = page.jobs["daily:netease"]
            backend.musicSources = []
            backend.catalogReady(late, "netease", "daily", rows, "")
            compare(page.rows.length, 0)
            tryVerify(() => !Object.keys(page.jobs).length)
        }

        function test_recent_terms_deduplicate_and_clear() {
            const page = createTemporaryObject(fixture, parent)
            verify(page)
            for (let i = 0; i < 10; ++i)
                page.recordSearch(" term " + i + " ")
            page.recordSearch("term 5")
            page.recordSearch("   ")
            compare(page.recentSearches.length, 8)
            compare(page.recentSearches[0], "term 5")
            compare(page.recentSearches[1], "term 9")
            const clear = findChild(page, "clearRecentSearches")
            tryVerify(() => clear.visible && (clear.x > 0 || clear.y > 0))
            mouseClick(clear)
            compare(page.recentSearches.length, 0)
            verify(clear.visible)
            verify(!clear.enabled)
            compare(clear.text, "清空历史")
        }
    }
}
