import QtQuick
import QtQuick.Window
import org.kde.layershell 1.0 as LayerShell
import MaiaFrontend
import "dock"
import "library"
import "@DRIVER@" as Driver

// Maia's dock with the App Library, driven by run.py (copied into the frontend's shell/ as
// _test.qml): the pinned applications with the running ones. A layer surface over the screen as
// the session's LayerTop: not a window of the window list, clicks into it do not move the focus of
// the applications' windows; the keyboard only while the App Library is open.
Window {
    id: win

    width: 1280
    height: 800
    visible: true
    color: "transparent"
    flags: Qt.FramelessWindowHint

    LayerShell.Window.scope: "maia-top-layer"
    LayerShell.Window.layer: LayerShell.Window.LayerTop
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorBottom
                               | LayerShell.Window.AnchorLeft | LayerShell.Window.AnchorRight
    LayerShell.Window.exclusionZone: -1
    LayerShell.Window.keyboardInteractivity: dock.libraryOpen ? LayerShell.Window.KeyboardInteractivityExclusive
                                                              : LayerShell.Window.KeyboardInteractivityNone

    property int lastCommand: 0
    property var frameTimes: []
    property bool recording: false

    Dock {
        id: dock

        edge: Qt.BottomEdge
    }

    AppLibrary {
        id: library

        anchors.fill: parent
        open: dock.libraryOpen
        originItem: dock.libraryButton
        dockEdge: dock.edge
        onCloseRequested: dock.libraryOpen = false
        onMenuRequested: (application, item) => dock.openMenu(application, item)
    }

    function report(n, data) {
        console.warn("TEST " + JSON.stringify({ n: n, data: data }))
    }
    function centre(item) {
        const p = item.mapToItem(null, item.width / 2, item.height / 2)
        return { x: p.x, y: p.y }
    }
    // The dock's menu: a window among the dock's objects
    function menu() {
        return Array.prototype.find.call(dock.data, o => o.popup !== undefined && o.entry !== undefined)
    }
    function buttons() {
        return Driver.findAll(dock, i => typeof i.objectName === "string" && i.objectName.startsWith("dock:"))
                     .sort((a, b) => a.mapToItem(null, 0, 0).x - b.mapToItem(null, 0, 0).x)
    }

    function run(n, action, arg) {
        switch (action) {
        case "state": {
            const m = menu()
            report(n, {
                dock: buttons().map(b => ({ name: b.objectName.substring(5), running: b.running, active: b.active, at: centre(b), slide: b.slideOffset })),
                pins: dock.pins.ids,
                library: { open: library.open, button: centre(dock.libraryButton),
                           items: Driver.findAll(library, i => typeof i.objectName === "string" && i.objectName.startsWith("library:") && i.visible)
                                        .map(i => ({ id: i.objectName.substring(8), at: centre(i) })) },
                menu: m && m.visible ? Driver.findAll(m.contentItem, i => i.text !== undefined && i.hasSubmenu !== undefined && i.visible && i.text.length > 0)
                                          .map(i => ({ text: i.text, at: centre(i) })) : []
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
