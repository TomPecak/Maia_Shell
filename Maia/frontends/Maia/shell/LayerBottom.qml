import QtQuick
import org.kde.layershell 1.0 as LayerShell
import Maia.Displays

import Maia.Backend

import "menu"
import "widgets"

Window{
    id: root

    visible: true


    // On the primary screen, moved when it changes (Maia.Displays); the wallpaper alone on the
    // other screens (below)
    ScreenPlacement.screen: Displays.primaryScreen

    // Na Waylandzie pozycji okna nie ustawia się przez x/y (kompozytor je ignoruje),
    // tylko przez layer-shell: warstwę i kotwiczenie do krawędzi ekranu (tu: wszystkie cztery,
    // więc rozmiar daje kompozytor).
    // The background layer: the wallpaper does not change, it is drawn once. What changes on the
    // desktop (the widgets) has a small surface of its own on the bottom layer (WidgetsWindow).
    LayerShell.Window.scope: "maia-bottom-layer"
    LayerShell.Window.layer: LayerShell.Window.LayerBackground
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorRight | LayerShell.Window.AnchorBottom | LayerShell.Window.AnchorLeft
    // -1: the wallpaper stays full screen below the dock. 0 would mean "move away from the exclusion
    // zones of other surfaces", and the compositor would shrink it when the dock reserves its strip.
    LayerShell.Window.exclusionZone: -1
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone

    color: "orange"

    Image {
        id: wallpaper
        anchors.fill: parent
        source: Qt.resolvedUrl("../assets/waves-macos-big-sur.jpg")


    }

    // A right click on the wallpaper opens the context menu of the desktop
    TapHandler {
        acceptedButtons: Qt.RightButton
        onTapped: eventPoint => desktopMenu.popup(eventPoint.position.x, eventPoint.position.y)
    }

    DesktopMenu {
        id: desktopMenu
    }

    // The wallpaper on every other screen: a window per screen, made and dropped as screens come
    // and go (or another one becomes the primary)
    Instantiator {
        model: ScreensModel {
            except: Displays.primaryScreen ? Displays.primaryScreen : root.ScreenPlacement.windowScreen
        }
        delegate: ScreenWallpaperWindow {
            required property var model

            targetScreen: model.screen
            wallpaperSource: wallpaper.source
        }
    }

    // The column of widgets in the top right corner: a window of its own (the bottom layer)
    WidgetsState {
        id: widgetsState
    }

    WidgetsWindow {
        id: widgetsWindow

        wallpaperSource: wallpaper.source

        ClockWidget {
            grid: widgetsWindow.grid
            widgetsState: widgetsState
        }
    }


    // A list of the fonts on the wallpaper, for trying out the smoothness of scrolling (off for now)
    // AvailableFonts{
    //     anchors.right: parent.right
    //     anchors.bottom: parent.bottom
    // }


}
