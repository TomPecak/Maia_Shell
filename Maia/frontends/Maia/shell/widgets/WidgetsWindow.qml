import QtQuick
import org.kde.layershell 1.0 as LayerShell

import MaiaFrontend

// The window of the desktop's widgets: a small layer surface of its own in the top right corner
// (the bottom layer, under the applications' windows, over the wallpaper on the background layer).
//
// Its own surface, not a part of the wallpaper's window: Qt Quick draws a whole window at every
// frame and the compositor composes the whole of it again, so a ticking second hand in the
// full-screen wallpaper redrew a 4K screen many times a second. Here only this rectangle is drawn.
//
// It is as large as the column of widgets and a strip more on the top and on the right: when the
// dock moves to the top or the right edge, the column slides away from it inside the window (an
// animation; moving the surface itself would jump). Around the cards room for their shadows. Only
// the cards take the pointer (MaskArea in WidgetCard): clicks on the rest reach the desktop.
Window {
    id: window

    // The wallpaper's file, drawn here too (not shown) for the glass of a card
    required property url wallpaperSource
    // TEMPORARY: the window's bounds, tinted, to see them while trying it out
    readonly property bool showBounds: true

    // Room for the cards' shadows (WidgetCard: blur 20, offset 4)
    readonly property int shadowRoom: 28

    readonly property alias grid: widgets
    default property alias content: widgets.data

    width: widgets.width + widgets.margin + ShellState.dockStrip + shadowRoom
    height: widgets.height + widgets.margin + ShellState.dockStrip + shadowRoom
    color: showBounds ? Qt.rgba(0, 0, 0, 0.25) : "transparent"
    flags: Qt.FramelessWindowHint
    transientParent: null
    visible: true

    LayerShell.Window.scope: "maia-widgets"
    LayerShell.Window.layer: LayerShell.Window.LayerBottom
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorRight
    // Its place does not depend on the dock's strip: the column keeps clear of it inside
    LayerShell.Window.exclusionZone: -1
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone

    // The wallpaper as the screen shows it, placed so that its pixels lie where they lie on the
    // screen (the window is at the top right corner)
    Image {
        id: backdrop

        x: -(Screen.width - window.width)
        y: 0
        width: Screen.width
        height: Screen.height
        source: window.wallpaperSource
        asynchronous: true
        visible: false
    }

    WidgetGrid {
        id: widgets

        backdrop: backdrop
    }
}
