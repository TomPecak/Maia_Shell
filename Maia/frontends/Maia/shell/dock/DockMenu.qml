import QtQuick
import org.kde.layershell 1.0 as LayerShell
import Maia.Displays

import Maia.Apps

import "../menu"

// The menu of an application in the dock or in the App Library (a right click), as the macOS
// Dock's: the application's name (a new window of it), "Keep in Dock" or "Remove from Dock", and,
// while it runs, "Close Window" ("Close All Windows"). It opens away from the dock's edge, out of
// the button.
//
// Like the desktop menu, a transparent window over the whole screen, shown only while the menu is
// open: a click outside closes it, as do Escape and the loss of the keyboard focus. The list it
// changes is the dock's (Dock.pins): the dock follows at once.
Window {
    id: window

    // The dock's pinned applications
    property PinnedApps pins: null
    // The application of the menu: { appId, name, iconSource, windowIds (none: not running) }
    property var entry: null
    readonly property bool open: entry !== null
    readonly property bool kept: open && pins !== null && pins.ids.includes(entry.appId)
    // Where it opens from (a point on the screen) and the edge of the dock it opens away from
    property point position: Qt.point(0, 0)
    property int edge: Qt.BottomEdge

    readonly property int screenMargin: 12

    // "Close Window": the dock closes the windows of the application that has the first of these
    signal closeRequested(var windowIds)

    function popup(application, x, y, dockEdge) {
        position = Qt.point(x, y)
        edge = dockEdge
        const again = open
        entry = application
        if (again)
            panel.replay()
    }

    function close() {
        entry = null
    }

    width: Screen.width
    height: Screen.height
    color: "transparent"
    flags: Qt.FramelessWindowHint
    transientParent: null
    visible: open || panel.visible

    // On the primary screen, moved when it changes (Maia.Displays)
    ScreenPlacement.screen: Displays.primaryScreen
    LayerShell.Window.scope: "maia-dock-menu"
    LayerShell.Window.layer: LayerShell.Window.LayerOverlay
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorBottom
                               | LayerShell.Window.AnchorLeft | LayerShell.Window.AnchorRight
    LayerShell.Window.exclusionZone: -1
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityOnDemand
    LayerShell.Window.activateOnShow: true

    onOpenChanged: d.hadFocus = false

    // Close when the window loses the keyboard focus, e.g. after a global shortcut
    onActiveChanged: {
        if (active) {
            d.hadFocus = true
        } else if (d.hadFocus && open) {
            d.hadFocus = false
            close()
        }
    }

    Shortcut {
        sequence: "Escape"
        enabled: window.open
        onActivated: window.close()
    }

    // Outside of the menu: a click closes it
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        onPressed: window.close()
    }

    MenuPanel {
        id: panel

        readonly property real gap: 10

        open: window.open
        x: {
            if (window.edge === Qt.LeftEdge)
                return window.position.x + gap
            if (window.edge === Qt.RightEdge)
                return window.position.x - width - gap
            return Math.max(window.screenMargin, Math.min(window.position.x - width / 2, window.width - width - window.screenMargin))
        }
        y: {
            if (window.edge === Qt.TopEdge)
                return window.position.y + gap
            if (window.edge === Qt.BottomEdge)
                return window.position.y - height - gap
            return Math.max(window.screenMargin, Math.min(window.position.y - height / 2, window.height - height - window.screenMargin))
        }
        // Grows out of the button
        transformOrigin: window.edge === Qt.LeftEdge ? Item.Left
                       : window.edge === Qt.RightEdge ? Item.Right
                       : window.edge === Qt.TopEdge ? Item.Top : Item.Bottom

        // A new window of the application
        MenuItem {
            objectName: "openItem"
            text: window.open ? window.entry.name : ""
            iconSource: window.open ? window.entry.iconSource : ""
            onClicked: {
                const appId = window.entry.appId
                window.close()
                Apps.launch(appId, [], window, error => {
                    if (error.length > 0)
                        console.warn("[Maia] " + appId + ": " + error)
                })
            }
        }

        MenuSeparator {}

        MenuItem {
            objectName: "keepItem"
            text: window.kept ? qsTr("Remove from Dock") : qsTr("Keep in Dock")
            iconName: window.kept ? "window-unpin-symbolic" : "pin-symbolic"
            onClicked: {
                const appId = window.entry.appId
                const report = error => {
                    if (error.length > 0)
                        console.warn("[Maia] " + appId + ": " + error)
                }
                if (window.kept)
                    window.pins.unpin(appId, report)
                else
                    window.pins.pin(appId, "", report)
                window.close()
            }
        }

        MenuSeparator {
            group: true
            visible: window.open && window.entry.windowIds.length > 0
        }

        MenuItem {
            objectName: "closeItem"
            visible: window.open && window.entry.windowIds.length > 0
            text: window.open && window.entry.windowIds.length > 1 ? qsTr("Close All Windows") : qsTr("Close Window")
            iconName: "window-close-symbolic"
            onClicked: {
                window.closeRequested(window.entry.windowIds)
                window.close()
            }
        }
    }

    QtObject {
        id: d

        property bool hadFocus: false
    }
}
