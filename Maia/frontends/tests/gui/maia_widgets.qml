import QtQuick
import QtQuick.Window
import org.kde.layershell 1.0 as LayerShell
import MaiaFrontend
import "widgets"
import "@DRIVER@" as Driver

// Maia's widgets on the wallpaper, driven by run.py (copied into the frontend's shell/ as
// _test.qml): the clock in each of its styles, light and dark, its switch under the pointer
Window {
    id: win

    width: 1280
    height: 800
    visible: true
    color: "black"
    flags: Qt.FramelessWindowHint

    LayerShell.Window.scope: "maia-bottom-layer"
    LayerShell.Window.layer: LayerShell.Window.LayerBottom
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorBottom
                               | LayerShell.Window.AnchorLeft | LayerShell.Window.AnchorRight
    LayerShell.Window.exclusionZone: -1
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone

    property int lastCommand: 0
    property var frameTimes: []
    property bool recording: false

    Image {
        id: wallpaper

        anchors.fill: parent
        source: Qt.resolvedUrl("../assets/waves-macos-big-sur.jpg")
        fillMode: Image.PreserveAspectCrop
    }

    WidgetsState {
        id: widgetsState
    }

    WidgetGrid {
        id: widgets

        backdrop: wallpaper

        ClockWidget {
            id: clockWidget

            grid: widgets
            widgetsState: widgetsState
        }
    }

    function report(n, data) {
        console.warn("TEST " + JSON.stringify({ n: n, data: data }))
    }

    function run(n, action, arg) {
        switch (action) {
        case "state": {
            const p = clockWidget.mapToItem(null, 0, 0)
            const button = name => {
                const b = Driver.findAll(clockWidget, i => i.objectName === name)[0]
                const c = b.mapToItem(null, b.width / 2, b.height / 2)
                return { x: c.x, y: c.y }
            }
            report(n, { style: clockWidget.style, material: clockWidget.material, hovered: clockWidget.hovered,
                        styleButton: button("styleButton"), materialButton: button("materialButton"),
                        card: { x: p.x, y: p.y, width: clockWidget.width, height: clockWidget.height } })
            return
        }
        case "style":
            widgetsState.setClockStyle(arg)
            break
        case "material":
            widgetsState.setClockMaterial(arg)
            break
        case "dark":
            Theme.setDark(arg === "true")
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
