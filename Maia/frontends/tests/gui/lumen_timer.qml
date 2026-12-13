import QtQuick
import LumenFrontend
import "windows"
import "@DRIVER@" as Driver

// Lumen's kitchen timer, driven by run.py (copied into the frontend's shell/ as _test.qml): its
// layer (the widgets' while set or counting, over the windows while its alarm lasts)
TimerWindow {
    id: timer

    property int lastCommand: 0

    function report(n, data) {
        console.warn("TEST " + JSON.stringify({ n: n, data: data }))
    }
    // The countdown: an object of the window (its ids are private to it)
    function countdown() {
        return Array.prototype.find.call(timer.data, o => o.elapsed !== undefined && o.toggle !== undefined)
    }

    function run(n, action, arg) {
        const c = countdown()
        switch (action) {
        case "state":
            report(n, { status: c.status, remaining: c.remaining })
            return
        case "start":
            c.start(Number(arg))
            break
        case "pause":
            c.pause()
            break
        case "resume":
            c.resume()
            break
        case "add":
            c.add(Number(arg))
            break
        case "stop":
            c.reset()
            break
        }
        report(n, "ok")
    }

    Timer {
        interval: 40
        running: true
        repeat: true
        onTriggered: timer.lastCommand = Driver.poll("@COMMANDS@", timer.lastCommand, timer.run)
    }
}
