import QtQuick
import LumenFrontend
import "windows"
import "@DRIVER@" as Driver

// Lumen's start menu alone, driven by run.py (copied into the frontend's shell/ as _test.qml)
StartMenuWindow {
    id: menu

    property int lastCommand: 0
    property var frameTimes: []
    property bool recording: false

    function report(n, data) {
        console.warn("TEST " + JSON.stringify({ n: n, data: data }))
    }
    function lists() {
        return Driver.findAll(menu.contentItem, i => i instanceof ListView)
    }
    function textItem(text) {
        return Driver.findAll(menu.contentItem, i => i instanceof Text && i.text === text && i.visible && i.width > 0)[0]
    }
    function names(list) {
        const out = []
        for (let i = 0; i < Math.min(list.count, 8); ++i) {
            const item = list.itemAtIndex(i)
            out.push(item ? item.text : "?")
        }
        return out
    }

    function run(n, action, arg) {
        switch (action) {
        case "show":
            Shell.activeFlyout = "start"
            break
        case "hide":
            Shell.closeFlyouts()
            break
        case "page":
            menu.page = arg
            break
        case "state": {
            const all = lists()[0], results = lists()[1]
            const button = textItem("All apps")
            const first = results.itemAtIndex(0)
            report(n, {
                open: menu.open,
                all: { count: all.count, delegates: Driver.findAll(all.contentItem, i => i.appId !== undefined).length,
                       names: names(all) },
                results: { count: results.count, current: results.currentIndex, names: names(results),
                           first: first ? Driver.geometry(first, menu.contentItem) : null },
                focus: menu.activeFocusItem ? String(menu.activeFocusItem) : "",
                button: button ? Driver.geometry(button, menu.contentItem) : null
            })
            return
        }
        case "record":
            frameTimes = []
            recording = true
            break
        case "stop":
            recording = false
            // The first one measures from before the recording
            report(n, Driver.stats(frameTimes.slice(1)))
            return
        case "scroll": {
            // The list of all applications, top to bottom in `arg` ms
            const all = lists()[0]
            scroller.target = all
            scroller.from = 0
            scroller.to = Math.max(0, all.contentHeight - all.height)
            scroller.duration = parseInt(arg)
            scroller.restart()
            break
        }
        case "shot":
            menu.contentItem.grabToImage(r => { r.saveToFile(arg); report(n, arg) })
            return
        }
        report(n, "ok")
    }

    NumberAnimation { id: scroller; property: "contentY" }

    FrameAnimation {
        running: menu.recording
        onTriggered: menu.frameTimes.push(frameTime * 1000)
    }

    Timer {
        interval: 40
        running: true
        repeat: true
        onTriggered: menu.lastCommand = Driver.poll("@COMMANDS@", menu.lastCommand, menu.run)
    }
}
