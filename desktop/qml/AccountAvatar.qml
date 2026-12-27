import QtQuick

// 每个有效账号占等角扇区。直接裁切绘制，兼容没有着色器的 Qt 软件渲染后端。
Item {
    id: root
    required property var accounts
    readonly property int count: Math.min(3, accounts.length)
    implicitWidth: 36
    implicitHeight: width
    Theme { id: theme }

    Rectangle {
        anchors.fill: parent
        radius: width / 2
        color: theme.accentSoft
        LineIcon {
            visible: root.count === 0
            name: "account"
            anchors.centerIn: parent
            width: parent.width * 0.53
            height: width
            color: theme.accentDeep
        }
    }

    Canvas {
        id: face
        anchors.fill: parent
        property var rows: root.accounts
        property color divider: theme.bgContent
        property var loaded: []
        onRowsChanged: reload()
        onDividerChanged: requestPaint()
        onImageLoaded: requestPaint()
        Component.onCompleted: reload()
        function reload() {
            const next = (rows || []).slice(0, 3).map(row => row.avatar).filter(url => !!url)
            for (const url of loaded) if (!next.includes(url)) unloadImage(url)
            for (const url of next) if (!loaded.includes(url)) loadImage(url)
            loaded = next
            requestPaint()
        }
        onPaint: {
            const ctx = getContext("2d")
            ctx.reset()
            const n = root.count
            if (!n) return
            const r = width / 2, arc = Math.PI * 2 / n
            for (let i = 0; i < n; i++) {
                const row = rows[i]
                const start = i * arc - Math.PI / 2
                const mid = start + arc / 2
                const dx = n > 1 ? Math.cos(mid) * r * 0.48 : 0
                const dy = n > 1 ? Math.sin(mid) * r * 0.48 : 0
                ctx.save()
                ctx.beginPath()
                if (n > 1) ctx.moveTo(r, r)
                ctx.arc(r, r, r, start, start + arc)
                ctx.closePath()
                ctx.clip()
                ctx.fillStyle = row.id === "bilibili" ? "#e66490" : row.id === "qqmusic" ? "#149861" : "#e44452"
                ctx.fillRect(0, 0, width, height)
                if (row.avatar && isImageLoaded(row.avatar)) {
                    ctx.drawImage(row.avatar, dx, dy, width, height)
                } else {
                    ctx.fillStyle = "white"
                    ctx.textAlign = "center"
                    ctx.textBaseline = "middle"
                    ctx.font = "bold " + Math.round(width * (n === 1 ? 0.42 : 0.25)) + "px sans-serif"
                    ctx.fillText((row.nickname || row.name || "?").charAt(0), r + dx, r + dy)
                }
                if (n > 1) {
                    ctx.strokeStyle = divider
                    ctx.lineWidth = Math.max(1, width / 50)
                    ctx.stroke()
                }
                ctx.restore()
            }
        }
    }
}
