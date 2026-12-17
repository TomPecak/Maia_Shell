import QtQuick
import Maia.Displays
import MaiaFrontend
import "@DRIVER@" as Driver

// Maia's shell on two screens, driven by run.py (copied into the frontend's shell/ as _test.qml):
// its bottom layer (the wallpaper, the widgets) with its top layer (the dock, the Control Center)
// in one process, as two of the shell's processes would show them. Which screen is the primary
// one, and another one chosen (as Maia Settings does); where the surfaces are, the scenario asks
// the compositor.
LayerBottom {
    id: shell

    property int lastCommand: 0

    LayerTop {}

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
