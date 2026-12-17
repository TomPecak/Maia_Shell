import QtQuick
import Maia.Displays
import LumenFrontend
import "@DRIVER@" as Driver

// The whole of Lumen on two screens, driven by run.py (copied into the frontend's shell/ as
// _test.qml): which screen is the primary one, and another one chosen (as Maia Settings does).
// Where the surfaces are, the scenario asks the compositor.
Main {
    id: shell

    property int lastCommand: 0

    function report(n, data) {
        console.warn("TEST " + JSON.stringify({ n: n, data: data }))
    }

    function run(n, action, arg) {
        switch (action) {
        case "state":
            report(n, { available: Displays.available, primary: Displays.primaryName,
                        primaryScreen: Displays.primaryScreen ? Displays.primaryScreen.name : "",
                        screens: Qt.application.screens.map(s => s.name) })
            return
        case "flyout":
            Shell.activeFlyout = arg
            break
        case "primary": {
            const outputs = Displays.outputs
            for (let row = 0; row < outputs.count; ++row) {
                const index = outputs.index(row, 0)
                if (outputs.data(index, OutputsModel.NameRole) === arg)
                    Displays.setPrimary(outputs.data(index, OutputsModel.IdRole))
            }
            break
        }
        }
        report(n, "ok")
    }

    Timer {
        interval: 40
        running: true
        repeat: true
        onTriggered: shell.lastCommand = Driver.poll("@COMMANDS@", shell.lastCommand, shell.run)
    }
}
