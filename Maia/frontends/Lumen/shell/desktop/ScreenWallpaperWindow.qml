import QtQuick
import org.kde.layershell 1.0 as LayerShell
import Maia.Displays

import LumenFrontend

// The desktop of a screen other than the primary one: the wallpaper only (the clock, the menus
// and the widgets are on the primary screen). A click closes the open flyout, as on the desktop.
Window {
    id: screenDesktop

    // The screen it covers
    required property var targetScreen

    color: "black"
    flags: Qt.FramelessWindowHint
    // Not over the desktop (Main.qml): a window of its own on its own screen
    transientParent: null
    visible: true
    title: "Lumen"

    ScreenPlacement.screen: targetScreen
    LayerShell.Window.scope: "lumen-desktop"
    LayerShell.Window.layer: LayerShell.Window.LayerBackground
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorBottom
                               | LayerShell.Window.AnchorLeft | LayerShell.Window.AnchorRight
    LayerShell.Window.exclusionZone: -1
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone

    Wallpaper {
        anchors.fill: parent
    }

    TapHandler {
        onTapped: Shell.closeFlyouts()
    }
}
