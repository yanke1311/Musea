import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: comments
    required property QtObject controller
    required property bool panelOpen
    signal showLogin()
    Theme { id: theme }
    readonly property string video: controller.currentBvid
    property var rows: []
    property var loading: 0
    property int nextPage: 0
    property int failedPage: 0
    property var total: 0
    property string errorText: ""
    property var thread: null
    property var savedView: null
    property var expandedRows: ({})
    property bool ready: false
    readonly property var topLevelTotal: thread ? savedView.total : total
    spacing: 6

    function requestPage(page) {
        if (!panelOpen || !video || loading || !page) return
        errorText = ""
        failedPage = page
        loading = controller.loadComments(page, thread ? thread.id : "")
        if (!loading) errorText = "当前视频无法读取评论"
    }

    function reset() {
        loading = 0
        nextPage = 0
        failedPage = 0
        total = 0
        rows = []
        thread = null
        savedView = null
        expandedRows = ({})
        errorText = ""
        list.positionViewAtBeginning()
        requestPage(1)
    }

    function toggleExpanded(id) {
        const next = Object.assign({}, expandedRows)
        next[id] = !expandedRows[id]
        expandedRows = next
    }

    function openThread(comment) {
        savedView = {rows: rows, total: total, nextPage: nextPage, y: list.contentY}
        loading = 0
        thread = comment
        rows = []
        total = 0
        nextPage = 0
        list.positionViewAtBeginning()
        requestPage(1)
    }

    function restoreScroll(position) {
        list.forceLayout()
        list.contentY = Math.max(list.originY, position)
    }

    Component.onCompleted: { ready = true; reset() }
    onPanelOpenChanged: if (ready) reset()
    onVideoChanged: if (ready) reset()
    Connections {
        target: comments.controller
        function onAccountChanged() { if (comments.panelOpen) comments.reset() }
        function onCommentsAvailable(request, rows, total, next, error) {
            if (!comments.panelOpen || request !== comments.loading) return
            comments.loading = 0
            comments.errorText = error
            if (error) return
            const append = comments.failedPage > 1
            const scrollPosition = list.contentY
            const seen = new Set(comments.rows.map(row => row.id))
            comments.rows = comments.rows.concat(rows.filter(row => {
                if (seen.has(row.id)) return false
                seen.add(row.id)
                return true
            }))
            if (comments.failedPage === 1 || total > 0) comments.total = total
            comments.nextPage = next
            comments.failedPage = 0
            if (append) comments.restoreScroll(scrollPosition)
        }
    }

    RowLayout {
        Layout.fillWidth: true
        visible: comments.thread !== null || !comments.controller.accountName
        ToolButton {
            visible: comments.thread !== null
            text: "返回评论"
            onClicked: {
                const saved = comments.savedView
                comments.loading = 0
                comments.thread = null
                comments.savedView = null
                comments.rows = saved.rows
                comments.total = saved.total
                comments.nextPage = saved.nextPage
                comments.failedPage = 0
                comments.errorText = ""
                comments.restoreScroll(saved.y)
            }
        }
        Label {
            Layout.fillWidth: true
            text: comments.thread ? "评论回复" : "访客仅能看到部分评论"
            font.pixelSize: theme.caption
            color: theme.text2
        }
        ToolButton {
            visible: !comments.controller.accountName && comments.thread === null
            text: "登录 B 站"
            onClicked: comments.showLogin()
        }
    }
    ListView {
        id: list
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        SkeletonRows { anchors.fill: parent; kind: "comment"; imageHeight: 36; visible: !!comments.loading && !list.count && comments.thread===null }
        model: comments.rows
        ScrollBar.vertical: MuseaScrollBar {}
        header: CommentRow {
            width: list.width
            height: visible ? implicitHeight : 0
            visible: comments.thread !== null
            comment: comments.thread || {id: "", author: "", text: ""}
            quoted: true
            canOpenReplies: false
            expanded: Boolean(comments.expandedRows[comment.id])
            onToggleExpanded: comments.toggleExpanded(comment.id)
        }
        delegate: CommentRow {
            id: item
            required property var modelData
            width: list.width
            height: implicitHeight
            comment: modelData
            canOpenReplies: !comments.thread
            expanded: Boolean(comments.expandedRows[comment.id])
            onOpenReplies: comments.openThread(item.comment)
            onToggleExpanded: comments.toggleExpanded(item.comment.id)
        }
        Label {
            anchors.centerIn: parent
            visible: !list.count && !comments.loading && !comments.errorText
            text: comments.video ? "暂无可见评论" : "播放视频后可查看评论"
            color: theme.text2
        }
    }
    SkeletonRows { Layout.fillWidth: true; count: 1; kind: "comment"; imageHeight: 36; visible: !!comments.loading && (list.count>0 || comments.thread!==null) }
    Label {
        Layout.fillWidth: true
        visible: Boolean(text)
        text: comments.errorText
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
        color: theme.text2
    }
    ToolButton {
        id: more
        Layout.alignment: Qt.AlignHCenter
        visible: !comments.loading && (comments.nextPage > 0 || Boolean(comments.errorText))
        text: comments.errorText ? "重试" : comments.thread ? "加载更多回复" : "加载更多评论"
        horizontalPadding: 12
        implicitHeight: 32
        contentItem: Label { text: more.text; font.pixelSize: 12; verticalAlignment: Text.AlignVCenter; color: theme.accentDeep }
        background: Rectangle { radius: 8; color: more.hovered ? theme.bgHover : "transparent"; border.width: more.visualFocus ? 1 : 0; border.color: theme.accentDeep }
        onClicked: comments.requestPage(comments.errorText ? comments.failedPage : comments.nextPage)
    }
}
