import QtQuick
import QtTest
import "../qml" as Musea

Item {
    width: 64
    height: 64

    Rectangle {
        id: tile
        width: 24
        height: 24
        color: "white"

        Musea.LineIcon {
            id: glyph
            x: 0
            y: 0
            width: 13
            height: width
            name: "search"
            color: "black"
        }
    }

    TestCase {
        name: "LineIcon"
        when: windowShown

        function test_smallIcons_data() {
            return Object.keys(glyph.linePaths).concat(Object.keys(glyph.solidPaths)).map(
                name => ({ tag: name, name: name }))
        }

        function test_smallIcons(data) {
            glyph.name = data.name
            verify(waitForRendering(tile))
            const image = grabImage(tile)
            let hasInk = false
            let hasAntialiasedEdge = false
            for (let y = 0; y < image.height; ++y) {
                for (let x = 0; x < image.width; ++x) {
                    const red = image.red(x, y)
                    hasInk = hasInk || red < 128
                    hasAntialiasedEdge = hasAntialiasedEdge || (red > 16 && red < 240)
                }
            }
            verify(hasInk, "Missing icon: " + data.name)
            verify(hasAntialiasedEdge, "No antialiased pixels: " + data.name)
        }
    }
}
