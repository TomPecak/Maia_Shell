import QtQuick
import QtQuick.Window
import Maia.Apps
import XPLunaFrontend
import "startmenu"
import "@DRIVER@" as Driver

// XPLuna's start menu, full screen, driven by run.py (copied into the frontend's shell/ as
// _test.qml)
Window {
    id: win

    width: 1280
    height: 800
    visible: true
    visibility: Window.FullScreen
    color: "#3a6ea5"

    property int lastCommand: 0

    AppMenuContent {
        id: menu

        x: 40
        y: 40
    }

    // What "Pin to Start menu" and "Unpin from Start menu" do, without their menus: the same list
    PinnedApps {
        id: favorites

        scope: PinnedApps.Frontend
        frontend: "org.maia.xpluna"
        panel: "startMenu"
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
            const list = Driver.findAll(menu, i => i instanceof ListView)[0]
            const repeater = Driver.findAll(menu, i => i instanceof Repeater && i.model === undefined ? false : i instanceof Repeater)
                .filter(r => r.count === favorites.count)[0]
            const recent = []
            for (let i = 0; repeater && i < repeater.count; ++i)
                recent.push(repeater.itemAt(i))
            report(n, {
                all: { count: list.count, names: [0, 1, 2].map(i => list.itemAtIndex(i) ? list.itemAtIndex(i).name : "?") },
                favorites: { count: recent.length, names: recent.map(r => r.appName), first: recent.length > 0 ? center(recent[0]) : null },
                ids: favorites.ids
            })
            return
        }
        case "favorite":
            favorites.pin(arg)
            break
        case "unfavorite":
            favorites.unpin(arg)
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
