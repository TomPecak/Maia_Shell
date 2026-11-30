import QtQuick
import QtQuick.Window
import Maia.Apps
import GnomeFrontend
import "launcher"
import "dock"
import "@DRIVER@" as Driver

// Ubuntu 24.04's app launcher and dock, full screen, driven by run.py (copied into the frontend's
// shell/ as _test.qml)
Window {
    id: win

    width: 1280
    height: 800
    visible: true
    visibility: Window.FullScreen
    color: "#202020"

    property int lastCommand: 0

    AppLauncherContent {
        id: launcher

        x: 100
        width: 800
        height: 600
    }

    SidePanelContent {
        id: dock

        x: 0
        height: 700
    }

    // What "Pin to Dash" and "Unpin" do, without their native menus
    FavoritesModel {
        id: favorites
    }

    function report(n, data) {
        console.warn("TEST " + JSON.stringify({ n: n, data: data }))
    }
    function center(item) {
        const g = Driver.geometry(item, win.contentItem)
        return { x: g.x + g.width / 2, y: g.y + g.height / 2 }
    }

    function run(n, action, arg) {
        switch (action) {
        case "state": {
            const grid = Driver.findAll(launcher, i => i instanceof GridView)[0]
            const first = grid.itemAtIndex(0)
            const repeater = Driver.findAll(dock, i => i instanceof Repeater)[0]
            const pinned = []
            for (let i = 0; i < repeater.count; ++i)
                pinned.push(repeater.itemAt(i))
            const field = Driver.findAll(launcher, i => i instanceof TextInput)[0]
            report(n, {
                grid: { count: grid.count, names: [0, 1, 2].map(i => grid.itemAtIndex(i) ? grid.itemAtIndex(i).name : "?"),
                        first: first ? center(first) : null },
                dock: { count: repeater.count, first: pinned.length > 0 ? center(pinned[0]) : null },
                favorites: favorites.ids,
                search: field ? center(field) : null
            })
            return
        }
        case "favorite":
            favorites.add(arg)
            break
        case "unfavorite":
            favorites.remove(arg)
            break
        case "shot":
            win.contentItem.grabToImage(r => { r.saveToFile(arg); report(n, arg) })
            return
        }
        report(n, "ok")
    }

    Timer {
        interval: 40
        running: true
        repeat: true
        onTriggered: win.lastCommand = Driver.poll("@COMMANDS@", win.lastCommand, win.run)
    }
}
