import QtQuick
import org.kde.layershell 1.0 as LayerShell
import Maia.Displays

import LumenFrontend

// The menu of a taskbar button (a right click), as Windows 11's: the application's name (a new
// window of it), "Pin to taskbar" or "Unpin from taskbar", and "Close window" while it runs. Above
// the taskbar, centred on the button.
//
// Like the desktop menu, a transparent window over the whole screen, shown only while the menu is
// open: a click outside closes it, as do Escape and the loss of the keyboard focus. The pinned
// list is the shell's (Shell.taskbarPins): a change shows on the taskbar at once.
Window {
    id: window

    readonly property var entry: Shell.appMenu
    readonly property bool open: entry !== null
    readonly property bool pinnable: open && entry.appId.length > 0
    readonly property bool pinned: pinnable && Shell.taskbarPins.ids.includes(entry.appId)
    readonly property int screenMargin: Theme.spacingS

    width: Screen.width
    height: Screen.height
    color: "transparent"
    flags: Qt.FramelessWindowHint
    transientParent: null
    visible: open || menu.visible

    // On the primary screen, moved when it changes (Maia.Displays)
    ScreenPlacement.screen: Displays.primaryScreen
    LayerShell.Window.scope: "lumen-app-menu"
    LayerShell.Window.layer: LayerShell.Window.LayerOverlay
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorBottom
                               | LayerShell.Window.AnchorLeft | LayerShell.Window.AnchorRight
    // Same coordinates as the taskbar's buttons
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
            Shell.closeAppMenu()
        }
    }

    Connections {
        target: Shell

        function onAppMenuRequested() {
            menu.replay()
        }
    }

    Shortcut {
        sequence: "Escape"
        enabled: window.open
        onActivated: Shell.closeAppMenu()
    }

    // Outside of the menu: a click closes it
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        onPressed: Shell.closeAppMenu()
    }

    LMenu {
        id: menu

        readonly property point position: Shell.appMenuPosition

        open: window.open
        openUpwards: true
        x: Math.max(window.screenMargin, Math.min(position.x - width / 2, window.width - width - window.screenMargin))
        y: Math.max(window.screenMargin, position.y - height - Theme.spacingS)

        // A new window of the application (as a middle click on its button)
        LMenuItem {
            visible: window.pinnable
            text: window.open ? window.entry.name : ""
            iconSource: window.open ? window.entry.iconUrl : ""
            onClicked: {
                const appId = window.entry.appId
                Shell.closeAppMenu()
                Shell.launchApp(appId, window)
            }
        }

        LMenuItem {
            objectName: "pinItem"
            visible: window.pinnable
            text: window.pinned ? qsTr("Unpin from taskbar") : qsTr("Pin to taskbar")
            iconName: window.pinned ? "window-unpin-symbolic" : "pin-symbolic"
            onClicked: {
                Shell.togglePin(Shell.taskbarPins, window.entry.appId)
                Shell.closeAppMenu()
            }
        }

        LMenuSeparator {
            visible: window.pinnable && window.open && window.entry.windowIds.length > 0
        }

        LMenuItem {
            visible: window.open && window.entry.windowIds.length > 0
            text: window.open && window.entry.windowIds.length > 1 ? qsTr("Close all windows") : qsTr("Close window")
            iconName: "window-close-symbolic"
            onClicked: {
                Shell.closeTaskRequested(window.entry.windowIds)
                Shell.closeAppMenu()
            }
        }
    }

    QtObject {
        id: d

        property bool hadFocus: false
    }
}
