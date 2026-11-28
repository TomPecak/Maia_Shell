import QtQuick

// Explorer reads the places and drives of the engine's Files: the module is loaded before it
import Maia.Files

// Maia Files: the windows of the program. The first one opens at the start; a second start of
// the program (SingleInstance in main.cpp) and Ctrl+N open more; the program ends with its last
// window (QGuiApplication's quitOnLastWindowClosed).
QtObject {
    id: app

    // From the command line
    property string initialPath: ""
    property string initialView: ""
    property string initialSearch: ""
    property bool initialDetails: false

    property var windows: []

    function openWindow(path, view, search, details) {
        const window = windowComponent.createObject(null, {
            initialPath: path || Explorer.startPage,
            initialView: view || "",
            initialSearch: search || "",
            initialDetails: details === true,
            openWindow: target => app.openWindow(target)
        })
        windows = windows.concat([window])
        window.Component.destruction.connect(() => app.windows = app.windows.filter(w => w !== window))
        return window
    }

    // A second start: a window on its folder, in front
    function activate(path) {
        const window = openWindow(path)
        window.requestActivate()
    }

    readonly property Component windowComponent: Component {
        FileExplorerWindow {}
    }

    Component.onCompleted: {
        Explorer.files = Files
        openWindow(initialPath, initialView, initialSearch, initialDetails)
    }
}
