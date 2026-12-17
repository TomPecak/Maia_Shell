import QtQuick
import org.kde.layershell 1.0 as LayerShell
import Maia.Displays
import Maia.Appearance
import Maia.Session

import "desktop"
import "services"
import "windows"
import LumenFrontend

// Lumen: modern frontend of Maia Shell in the style of current desktop systems
// (centered taskbar, start menu, quick settings, notification center, widgets).
//
// Every part of the shell is a separate Wayland layer-shell surface, all of them run
// in this process and share Theme (design tokens) and Shell (state) singletons:
// - desktop (this window): wallpaper and desktop clock, background layer, on the primary screen
//   (Maia.Displays; every window of the shell is there), the wallpaper alone on the other screens,
// - taskbar: bottom edge, reserves its area,
// - flyouts: start menu, calendar and notifications, quick settings, widgets,
// - notification popups (Maia.Notifications.Center), bottom right above the taskbar,
// - context menu of the desktop, kitchen timer (a widget under the windows, its alarm over them),
Window {
    id: desktop

    width: Screen.width
    height: Screen.height
    color: "black"
    flags: Qt.FramelessWindowHint
    visible: true
    title: "Lumen"

    // On the primary screen, moved when it changes (Maia.Displays)
    ScreenPlacement.screen: Displays.primaryScreen
    LayerShell.Window.scope: "lumen-desktop"
    LayerShell.Window.layer: LayerShell.Window.LayerBackground
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorBottom
                               | LayerShell.Window.AnchorLeft | LayerShell.Window.AnchorRight
    // Covers the whole screen, also under the taskbar
    LayerShell.Window.exclusionZone: -1
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone

    // Lumen's window decoration the first time (assets/decorations/Se7enAero); afterwards what
    // the user chose while Lumen ran (Maia.Appearance)
    FrontendLook {
        frontend: "Lumen"
        windowDecoration: "aurorae-svg:Se7enAero"
    }

    // The shared Shell state gets the session manager from here (see Shell.session)
    Binding {
        target: Shell
        property: "session"
        value: Session
    }

    Wallpaper {
        anchors.fill: parent
    }

    DesktopClock {
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.topMargin: Theme.spacingXL * 2
        anchors.rightMargin: Theme.spacingXL * 2
    }

    // A click on the desktop closes the open flyout
    TapHandler {
        onTapped: Shell.closeFlyouts()
    }

    // A right click opens the context menu of the desktop
    TapHandler {
        acceptedButtons: Qt.RightButton
        onTapped: eventPoint => Shell.openDesktopMenu(eventPoint.position.x, eventPoint.position.y)
    }

    // Colors of the applications follow the theme (when enabled in quick settings)
    AppColorSync {}

    // The wallpaper on every other screen: a window per screen, made and dropped as screens come
    // and go (or another one becomes the primary)
    Instantiator {
        model: ScreensModel {
            except: Displays.primaryScreen ? Displays.primaryScreen : desktop.ScreenPlacement.windowScreen
        }
        delegate: ScreenWallpaperWindow {
            required property var model

            targetScreen: model.screen
        }
    }

    TaskbarWindow {}
    StartMenuWindow {}
    CalendarWindow {}
    QuickSettingsWindow {}
    WidgetsWindow {}
    DesktopMenuWindow {}
    TrayPopupWindow {}
    AppMenuWindow {}
    TimerWindow {}
    NotificationPopupsWindow {}
}
