import QtQuick

import Maia.Appearance
import Maia.Backend

// The Maia frontend in the server process. It draws nothing itself: every part of the shell is a
// window in a process of its own (MProxyWindow), so that its animations have the render loop to
// themselves. Each window file places itself (layer-shell) and gives its own size.
QtObject {
    id: root

    // Maia's window decoration the first time: Oxygen ("Tlen"); afterwards what the user chose
    // while Maia ran (Maia.Appearance)
    property FrontendLook look: FrontendLook {
        frontend: "Maia"
        windowDecoration: "kdecoration:org.kde.oxygen"
    }

    // The dock, the Control Center, the notification center, the tray
    property MProxyWindow topLayer: MProxyWindow {
        source: "LayerTop.qml"
        proxyVisible: true
        swapInterval: 1
    }

    // The wallpaper and the desktop's menu
    property MProxyWindow bottomLayer: MProxyWindow {
        source: "LayerBottom.qml"
        proxyVisible: true
        swapInterval: 1
    }

    // Above everything, fullscreen windows included (notification banners). The process has no
    // window of its own to show: LayerOverlay.qml shows its surfaces only while they have something
    property MProxyWindow overlayLayer: MProxyWindow {
        source: "LayerOverlay.qml"
        proxyVisible: false
        swapInterval: 1
    }
}
