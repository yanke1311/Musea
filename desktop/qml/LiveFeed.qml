import QtQuick

// 只在实际展示一批时记录历史；后台预取不改变当前卡片和历史。
Item {
    id: live
    required property QtObject controller
    required property var daily
    required property string scope
    required property bool full
    required property bool waitingForDaily
    readonly property int size: full ? 12 : 4
    readonly property string section: full ? "live" : "home"
    readonly property string mode: controller.curatedMode ?? "light"
    property var history: ({})
    property var rows: []
    property var preview: []
    readonly property var displayRows: preview.length ? preview : rows
    property var reserve: []
    property bool loading: false
    property bool videoOnly: false
    readonly property var musicIds: videoOnly ? [] : (controller.musicSources || []).map(s => s.id)
    property var pending: ({})
    property string notice: ""
    property bool blocked: false
    readonly property bool fetching: Object.keys(pending).length > 0
    property int attempts: 0
    property int round: 0
    property bool ready: false
    property bool needsBatch: true
    readonly property var bundled: new Set((controller.bundledPicks || []).map(r => r.bvid))
    property var nextHistory: ({})
    function isVideo(row) {
        return !!row.bvid || (row.id || "").startsWith("mv:")
    }
    function available(row) {
        return row.bvid ? controller.biliActive : musicIds.includes(row.provider) && !!row.key
    }
    function select(commit) {
        const result = JSON.parse(controller.selectFeed(JSON.stringify({
            kind: "live", full, mode, history, round, daily, relax: attempts >= 2,
            pool: reserve.filter(available),
            discovery: controller.biliActive ? controller.discoveryRows : [],
            bundled: controller.biliActive ? controller.bundledPicks : []
        })))
        if (commit) nextHistory = result.history
        return result.rows
    }
    function fetchMore() {
        if (fetching || !visible) return
        const jobs = {}
        function query(id, count) {
            const seen = new Set(), seeds = []
            for (const song of daily) {
                if (id !== "bilibili" && song.provider !== id) continue
                const artist = song.author.split(" / ")[0].trim()
                if (!artist || seen.has(artist)) continue
                seen.add(artist)
                seeds.push({artist:artist,title:song.title || ""})
            }
            const songs = seeds.slice(0,count).map((_,i) => seeds[(round*count+i)%seeds.length])
            const key = JSON.stringify({songs:songs,round:round})
            jobs[id] = controller.browseMusic(id,"live",key)
            if (id !== "bilibili") jobs["mv:"+id] = controller.browseMusic(id,"liveVideos",key)
        }
        if (controller.biliActive && !blocked) query("bilibili",3)
        for (const id of musicIds) query(id,3)
        pending = jobs
        round++
    }
    function finish() {
        if (!loading) return
        limit.stop()
        pending = ({})
        loading = false
        if (rows.length === size || (!preview.length && rows.length)) {
            preview = []
            history = nextHistory
            controller.saveLiveHistory(JSON.stringify(history))
            if (controller.rememberHome && !videoOnly) controller.rememberHome("bilibili",section,rows)
        } else if (preview.length) {
            rows = preview
            preview = []
            notice = "暂时没有足够的新现场，已保留上一批"
        }
        if (!rows.length) notice = "现场来源暂时没有返回可用结果，请稍后重试"
        if (rows.length===size && !notice) prefetch.restart()
    }
    function fill() {
        if (!loading || !visible || fetching) return
        if (waitingForDaily && !daily.length && !attempts && seedDelay.running) return
        if (reserve.length || attempts || !musicIds.length) rows = select(true)
        if (!attempts && rows.length===size && rows.filter(isVideo).length < (full ? 8 : 3) && musicIds.length) rows = []
        if (rows.length===size || attempts>=2) {finish();return}
        attempts++
        fetchMore()
        if (!fetching) finish()
    }
    function next(background=false) {
        if (!ready || !visible || (!controller.biliActive && !musicIds.length)) return
        prefetch.stop()
        if (!background && rows.length) preview = rows
        notice = ""
        needsBatch = false
        loading = true
        attempts = 0
        rows = []
        limit.restart()
        seedDelay.restart()
        fill()
    }
    function invalidate(clearPool=true) {
        pending = ({})
        if (clearPool) reserve = []
        preview = []
        rows = []
        loading = false
        needsBatch = true
        prefetch.stop()
        limit.stop()
        Qt.callLater(start)
    }
    function start() {
        if (!ready || !visible || !needsBatch) return
        if (!videoOnly && controller.cachedLive) preview = controller.cachedLive(section).filter(available)
        next(true)
    }
    Component.onCompleted: {
        try { history = JSON.parse(controller.liveHistory()) || ({}) } catch (_) { history = ({}) }
        round = history.round || 0
        ready = true
        Qt.callLater(start)
    }
    readonly property bool playableOnly: controller.playableOnly ?? true
    onPlayableOnlyChanged: if (ready) invalidate()
    onScopeChanged: if (ready) invalidate()
    onModeChanged: if (ready) invalidate()
    onFullChanged: if (ready) invalidate(false)
    onVisibleChanged: if (ready) {
        if (visible) Qt.callLater(start)
        else if (loading) invalidate()
    }
    onDailyChanged: if (ready && daily.length) Qt.callLater(fill)
    onWaitingForDailyChanged: if (!waitingForDaily) Qt.callLater(fill)
    Timer {
        id: limit
        interval: 16000
        onTriggered: { live.rows = live.select(true); live.finish() }
    }
    Timer { id: seedDelay; interval: 1800; onTriggered: live.fill() }
    Timer { id: retryVideo; interval: 120000; onTriggered: live.blocked = false }
    Timer {
        id: prefetch
        interval: 700
        onTriggered: if (live.full && live.visible && !live.loading && live.select(false).filter(live.isVideo).length<8) live.fetchMore()
    }
    Connections {
        target: live.controller
        ignoreUnknownSignals: true
        function onDiscoveryChanged() { if (live.loading && !live.controller.discoveryBusy) live.fill() }
        function onCatalogReady(request,id,kind,items,error) {
            const slot = kind === "liveVideos" ? "mv:"+id : id
            if ((kind !== "live" && kind !== "liveVideos") || live.pending[slot] !== request) return
            const jobs = Object.assign({},live.pending)
            delete jobs[slot]
            live.pending = jobs
            if (error && id === "bilibili") {
                live.blocked = true
                retryVideo.restart()
            }
            if (!error && items.length) {
                const seen = new Set()
                // 每个来源留独立余量，避免慢返回的音频把已取到的视频挤出候选池。
                const incoming = items.filter(live.available)
                const same = r => (r.provider || "bilibili") === id && ((r.id || "").startsWith("mv:") === (kind==="liveVideos"))
                const prior = live.reserve.filter(same)
                const fresh = incoming.concat(prior).filter(r => {
                    const key = r.bvid || r.key
                    if (seen.has(key)) return false
                    seen.add(key)
                    return true
                }).slice(0,96)
                const other = live.reserve.filter(r => !same(r))
                live.reserve = fresh.concat(other)
            }
            if (live.loading) live.fill()
        }
    }
}
