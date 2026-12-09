import QtQuick
import LumenFrontend
import "windows"
import "@DRIVER@" as Driver

// Lumen's taskbar with its start menu and its buttons' menu, driven by run.py (copied into the
// frontend's shell/ as _test.qml): the pinned applications with the running ones
TaskbarWindow {
    id: taskbar

    property int lastCommand: 0
    property var frameTimes: []
    property bool recording: false

    StartMenuWindow { id: startMenu }
    AppMenuWindow { id: appMenu }

    function report(n, data) {
        console.warn("TEST " + JSON.stringify({ n: n, data: data }))
    }
    // An item's centre on the screen (the taskbar and the menus are layer surfaces at known places)
    function centre(item, window, origin) {
        const p = item.mapToItem(window.contentItem, item.width / 2, item.height / 2)
        return { x: origin.x + p.x, y: origin.y + p.y }
    }
    function buttons() {
        return Driver.findAll(taskbar.contentItem, i => typeof i.objectName === "string" && i.objectName.startsWith("task:"))
                     .sort((a, b) => a.mapToItem(null, 0, 0).x - b.mapToItem(null, 0, 0).x)
    }
    function menuItems(window) {
        return Driver.findAll(window.contentItem, i => i.text !== undefined && i.hasSubmenu !== undefined && i.visible)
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
            startMenu.page = arg
            break
        case "state": {
            const origin = { x: 0, y: taskbar.screenTop }
            // The start menu is centred above the taskbar (its window: run.py gives its place)
            report(n, {
                taskbar: buttons().map(b => ({ name: b.objectName.substring(5), running: b.running, active: b.active,
                                               at: centre(b, taskbar, origin) })),
                taskbarPins: Shell.taskbarPins.ids,
                startPins: Shell.startPins.ids,
                appMenu: appMenu.visible ? menuItems(appMenu).map(i => ({ text: i.text, at: centre(i, appMenu, { x: 0, y: 0 }) })) : [],
                startOpen: startMenu.open,
                startTiles: Driver.findAll(startMenu.contentItem, i => typeof i.objectName === "string" && i.objectName.startsWith("pinned:"))
                                  .map(t => ({ id: t.objectName.substring(7), at: t.mapToItem(startMenu.contentItem, t.width / 2, t.height / 2) })),
                startRows: Driver.findAll(startMenu.contentItem, i => i.appId !== undefined && i.visible && i.width > 0)
                                 .map(r => ({ id: r.appId, at: r.mapToItem(startMenu.contentItem, r.width / 2, r.height / 2) })),
                startMenuItems: Driver.findAll(startMenu.contentItem, i => i.objectName === "startPinItem" || i.objectName === "taskbarPinItem")
                                      .filter(i => i.visible && i.parent && i.parent.visible)
                                      .map(i => ({ text: i.text, at: i.mapToItem(startMenu.contentItem, i.width / 2, i.height / 2) }))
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
            taskbar.contentItem.grabToImage(r => { r.saveToFile(arg); report(n, arg) })
            return
        case "startShot":
            startMenu.contentItem.grabToImage(r => { r.saveToFile(arg); report(n, arg) })
            return
        }
        report(n, "ok")
    }

    FrameAnimation {
        running: taskbar.recording
        onTriggered: taskbar.frameTimes.push(frameTime * 1000)
    }

    Timer {
        interval: 40
        running: true
        repeat: true
        onTriggered: taskbar.lastCommand = Driver.poll("@COMMANDS@", taskbar.lastCommand, taskbar.run)
    }
}
