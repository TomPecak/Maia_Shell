import QtQuick
import org.kde.layershell 1.0 as LayerShell
import Maia.Displays

// The desktop of a screen other than the primary one: the wallpaper only (the widgets and the
// desktop's menu are on the primary screen). A window of the background layer, drawn once.
Window {
    id: screenDesktop

    // The screen it covers, and the wallpaper of the desktop
    required property var targetScreen
    required property url wallpaperSource

    color: "black"
    // A window of its own on its own screen, not one over the desktop (LayerBottom.qml)
    transientParent: null
    visible: true

    ScreenPlacement.screen: targetScreen
    LayerShell.Window.scope: "maia-bottom-layer"
    LayerShell.Window.layer: LayerShell.Window.LayerBackground
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorRight | LayerShell.Window.AnchorBottom | LayerShell.Window.AnchorLeft
    LayerShell.Window.exclusionZone: -1
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone

    Image {
        anchors.fill: parent
        source: screenDesktop.wallpaperSource
        asynchronous: true
    }
}
