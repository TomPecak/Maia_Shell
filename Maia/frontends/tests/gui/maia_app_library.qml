import QtQuick
import QtQuick.Window
import MaiaFrontend
import "library"
import "@DRIVER@" as Driver

// Maia's App Library alone, full screen, driven by run.py (copied into the frontend's shell/ as
// _test.qml)
Window {
    id: win

    width: 1280
    height: 800
    visible: true
    visibility: Window.FullScreen
    color: "#3a4a66"

    property int lastCommand: 0
    property var frameTimes: []
    property bool recording: false

    AppLibrary {
        id: library

        anchors.fill: parent
        onCloseRequested: open = false
    }

    function report(n, data) {
        console.warn("TEST " + JSON.stringify({ n: n, data: data }))
    }
    function grid() {
        return Driver.findAll(win.contentItem, i => i instanceof GridView)[0]
    }
    function names(view) {
        const out = []
        for (let i = 0; i < Math.min(view.count, 8); ++i) {
            const item = view.itemAtIndex(i)
            out.push(item ? item.name : "?")
        }
        return out
    }

    function run(n, action, arg) {
        switch (action) {
        case "show":
            library.open = true
            break
        case "state": {
            const view = grid()
            const first = view.itemAtIndex(0)
            report(n, {
                open: library.open,
                grid: { count: view.count, current: view.currentIndex, names: names(view),
                        delegates: Driver.findAll(view.contentItem, i => i.iconName !== undefined).length,
                        geometry: Driver.geometry(view, win.contentItem),
                        first: first ? Driver.geometry(first, win.contentItem) : null },
                focus: win.activeFocusItem ? String(win.activeFocusItem) : ""
            })
            return
        }
        case "record":
            frameTimes = []
            recording = true
            break
        case "stop":
            recording = false
            report(n, Driver.stats(frameTimes.slice(1)))
            return
        case "scroll": {
            const view = grid()
            scroller.target = view
            scroller.from = view.originY
            scroller.to = view.originY + Math.max(0, view.contentHeight - view.height)
            scroller.duration = parseInt(arg)
            scroller.restart()
            break
        }
        case "shot":
            win.contentItem.grabToImage(r => { r.saveToFile(arg); report(n, arg) })
            return
        }
        report(n, "ok")
    }

    NumberAnimation { id: scroller; property: "contentY" }

    FrameAnimation {
        running: win.recording
        onTriggered: win.frameTimes.push(frameTime * 1000)
    }

    Timer {
        interval: 40
        running: true
        repeat: true
        onTriggered: win.lastCommand = Driver.poll("@COMMANDS@", win.lastCommand, win.run)
    }
}
