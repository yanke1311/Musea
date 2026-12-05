import QtQuick
import QtTest
import "../qml" as Musea

Item {
    width: 620
    height: 520

    QtObject {
        id: backend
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
