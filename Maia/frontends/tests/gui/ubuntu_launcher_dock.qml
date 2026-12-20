import QtQuick
import QtQuick.Window
import org.kde.layershell 1.0 as LayerShell
import Maia.Apps
import GnomeFrontend
import "launcher"
import "dock"
import "@DRIVER@" as Driver

// Ubuntu 24.04's app launcher and dock, driven by run.py (copied into the frontend's shell/ as
// _test.qml): the dock's pinned applications with the running ones. A layer surface over the screen
// as the session's panels: not a window of the window list (it would be a running application of
// the dock), clicks into it do not move the focus of the applications' windows.
Window {
    id: win

    width: 1280
    height: 800
    visible: true
    color: "transparent"
    flags: Qt.FramelessWindowHint

    LayerShell.Window.scope: "ubuntu-test"
    LayerShell.Window.layer: LayerShell.Window.LayerTop
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorBottom
                               | LayerShell.Window.AnchorLeft | LayerShell.Window.AnchorRight
    LayerShell.Window.exclusionZone: -1
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityOnDemand

    property int lastCommand: 0
    property var frameTimes: []
    property bool recording: false

    AppLauncherContent {
        id: launcher

        x: 300
        width: 800
        height: 600
    }

    SidePanelContent {
        id: dock

        x: 0
        height: 700
    }

    // What "Pin to Dash" and "Unpin" do, without their native menus: the dock's list
    DockPins {
        id: pins
    }

    function report(n, data) {
        console.warn("TEST " + JSON.stringify({ n: n, data: data }))
    }
    function center(item) {
        const g = Driver.geometry(item, win.contentItem)
        return { x: g.x + g.width / 2, y: g.y + g.height / 2 }
    }
    // The dock's application buttons, top to bottom
    function buttons() {
        return Driver.findAll(dock, i => typeof i.objectName === "string" && i.objectName.startsWith("dock:"))
                     .sort((a, b) => a.mapToItem(null, 0, 0).y - b.mapToItem(null, 0, 0).y)
    }

    function run(n, action, arg) {
        switch (action) {
        case "state": {
            const grid = Driver.findAll(launcher, i => i instanceof GridView)[0]
            const first = grid.itemAtIndex(0)
            const field = Driver.findAll(launcher, i => i instanceof TextInput)[0]
            report(n, {
                grid: { count: grid.count, names: [0, 1, 2].map(i => grid.itemAtIndex(i) ? grid.itemAtIndex(i).name : "?"),
                        first: first ? center(first) : null },
                dock: buttons().map(b => ({ name: b.objectName.substring(5), running: !b.launcher, dots: b.dots,
                                            focused: b.focused, at: center(b) })),
                pins: pins.ids,
                search: field ? center(field) : null
            })
            return
        }
        case "pin":
            pins.pin(arg)
            break
        case "unpin":
            pins.unpin(arg)
            break
        case "record":
            frameTimes = []
            recording = true
            break
        case "stop":
            recording = false
            report(n, Driver.stats(frameTimes.slice(1)))
            return
        case "shot":
            win.contentItem.grabToImage(r => { r.saveToFile(arg); report(n, arg) })
            return
        }
        report(n, "ok")
    }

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
