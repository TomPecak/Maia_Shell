import QtQuick
import QtQuick.Layouts
import org.kde.layershell 1.0 as LayerShell
import Maia.Displays
import Maia.Apps
import Maia.Windows as Windows
import Maia.Notifications.Center
import Maia.Tray

import LumenFrontend

// Taskbar: a layer-shell strip at the bottom edge which reserves its area, so maximized
// windows and the flyouts are placed above it.
// Left: widgets (weather), center: start, search and the open windows,
// right: the system tray (the icons of applications, "^" for the ones they put away), network,
// volume and battery (open quick settings) and the clock (opens the calendar).
//
// The windows come from the Maia window service (Maia.Windows, Maia/services/windows): its
// TasksModel has the API of the Plasma task manager (org.kde.taskmanager), the service talks to
// KWin. Without the service (not started) the taskbar simply shows no windows.
//
// The pinned applications (Shell.taskbarPins, a list of the apps service) come first, as on
// Windows 11: a pinned application keeps its button whether it runs or not, and its window takes
// that button; the other windows follow. A right click opens the button's menu (AppMenuWindow:
// pin or unpin, a new window, close).
Window {
    id: taskbar

    width: Screen.width
    height: Theme.taskbarHeight
    color: "transparent"
    flags: Qt.FramelessWindowHint
    transientParent: null
    visible: true

    // On the primary screen, moved when it changes (Maia.Displays)
    ScreenPlacement.screen: Displays.primaryScreen
    LayerShell.Window.scope: "lumen-taskbar"
    LayerShell.Window.layer: LayerShell.Window.LayerTop
    LayerShell.Window.anchors: LayerShell.Window.AnchorBottom | LayerShell.Window.AnchorLeft | LayerShell.Window.AnchorRight
    LayerShell.Window.exclusionZone: Theme.taskbarHeight
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone

    // Where the taskbar begins on the screen (it is anchored to the bottom edge)
    readonly property real screenTop: Screen.height - height

    // How many tray icons fit between the centre (start, search, the windows) and quick settings.
    // "^" is counted always, so that its coming and going never changes the room.
    readonly property int trayRoom: {
        const free = (width - centerRow.width) / 2 - Theme.spacingL - Theme.spacingS
                     - quickSettingsButton.width - clockButton.width - 32 - 3 * Theme.spacingXS
        return Math.max(1, Math.floor(free / (32 + Theme.spacingXS)))
    }

    Binding {
        target: Shell
        property: "trayShownLimit"
        value: taskbar.trayRoom
    }

    Rectangle {
        anchors.fill: parent
        color: Theme.taskbar

        Behavior on color { ColorAnimation { duration: Theme.durationNormal } }

        // Hairline at the top edge
        Rectangle {
            width: parent.width
            height: 1
            color: Theme.stroke
        }
    }

    // --- Left: widgets ---

    SubtleButton {
        anchors.left: parent.left
        anchors.leftMargin: Theme.spacingS
        anchors.verticalCenter: parent.verticalCenter
        height: 40
        highlighted: Shell.activeFlyout === "widgets"
        Accessible.name: qsTr("Widgets")
        onClicked: Shell.toggleFlyout("widgets")

        contentItem: RowLayout {
            spacing: Theme.spacingS

            LIcon {
                size: 24
                iconName: "weather-few-clouds-symbolic"
                tint: Theme.accent
            }

            Column {
                LText { text: "18°C"; font.pixelSize: Theme.fontCaption; font.weight: Font.DemiBold }
                LText { text: qsTr("Partly sunny"); font.pixelSize: Theme.fontCaption; color: Theme.textSecondary }
            }
        }
    }

    // The pinned applications, then one entry per window, in the order the windows were opened
    Windows.TasksModel {
        id: tasksModel

        groupMode: Windows.TasksModel.GroupDisabled
        sortMode: Windows.TasksModel.SortManual
        launchers: Shell.taskbarPins
    }

    // "Close window" of the button's menu: the row that has the window (rows may have moved since)
    Connections {
        target: Shell

        function onCloseTaskRequested(windowIds) {
            if (!windowIds || windowIds.length === 0)
                return
            for (let row = 0; row < tasksModel.count; ++row) {
                const index = tasksModel.makeModelIndex(row)
                const ids = tasksModel.data(index, Windows.AbstractTasksModel.WinIdList) || []
                if (ids.indexOf(windowIds[0]) >= 0) {
                    tasksModel.requestClose(index)
                    return
                }
            }
        }
    }

    // --- Center: start, search, open windows ---

    // Dragging a button: the one dragged and its centre now (in centerRow); where it lands
    // (dropTarget) is shown by a mark, and pinned there at the release
    QtObject {
        id: drag

        property Item button: null
        property real x: 0
        readonly property var target: button ? taskbar.dropTarget(button, x) : null
    }

    // Where a dragged button lands: among the pinned (or right after them) it is pinned before the
    // next pinned button (`before`, "" the end); a button not pinned dropped among the running ones
    // stays as it is (null). As GNOME's dash and the macOS Dock: dropping pins, only the menu unpins.
    function dropTarget(dragged, x) {
        const list = Array.prototype.filter.call(centerRow.children, b => b !== dragged && b.objectName.startsWith("task:"))
        let pinnedEnd = -1
        for (const b of list) {
            if (b.pinnedApp)
                pinnedEnd = b.x + b.width
        }
        if (x > pinnedEnd + centerRow.spacing + dragged.width / 2) {
            // Beyond the pinned: a pinned button goes to their end, another one stays
            return dragged.pinnedApp ? { before: "", at: pinnedEnd + centerRow.spacing / 2 } : null
        }
        const next = list.findIndex(b => b.x + b.width / 2 > x)
        let before = ""
        for (let i = Math.max(0, next); next >= 0 && i < list.length; ++i) {
            if (list[i].holdsLauncher && list[i].appId !== dragged.appId) {
                before = list[i].appId
                break
            }
        }
        const at = next >= 0 ? list[next].x - centerRow.spacing / 2 : pinnedEnd + centerRow.spacing / 2
        return { before: before, at: at }
    }

    // The mark of the gap a dragged button lands in
    Rectangle {
        visible: drag.target !== null
        x: centerRow.x + (drag.target ? drag.target.at : 0) - width / 2
        anchors.verticalCenter: centerRow.verticalCenter
        width: 2
        height: 28
        radius: 1
        color: Theme.accent
        z: 2
    }

    Row {
        id: centerRow

        anchors.centerIn: parent
        spacing: Theme.spacingXS

        // Buttons that move (a pin, a drop) slide to their new place
        move: Transition {
            NumberAnimation { property: "x"; duration: Theme.durationNormal; easing.type: Theme.easingEnter }
        }

        SubtleButton {
            id: startButton

            width: 40
            height: 40
            highlighted: Shell.activeFlyout === "start"
            Accessible.name: qsTr("Start")
            onClicked: Shell.toggleFlyout("start")

            contentItem: Item {
                StartGlyph {
                    anchors.centerIn: parent
                    size: 22
                    active: startButton.highlighted
                    scale: startButton.pressed ? 0.82 : 1.0
                    Behavior on scale { NumberAnimation { duration: Theme.durationFast; easing.type: Theme.easingEnter } }
                }
            }
        }

        // Search opens the start menu with the search field focused
        SubtleButton {
            width: 40
            height: 40
            Accessible.name: qsTr("Search")
            onClicked: Shell.toggleFlyout("start")

            contentItem: Item {
                LIcon {
                    anchors.centerIn: parent
                    size: 18
                    iconName: "system-search-symbolic"
                }
            }
        }

        Repeater {
            model: tasksModel

            // A click starts a pinned application that does not run, activates a window, and
            // minimizes the active one (like Windows); a middle click opens a new window of the
            // application; a right click opens the button's menu
            delegate: TaskbarButton {
                id: taskButton

                required property var model
                required property int index
                // "firefox.desktop"; "" for a window of an application not known
                readonly property string appId: {
                    const url = String(model.LauncherUrlWithoutIcon || "")
                    return url.startsWith("applications:") ? url.substring(13) : ""
                }
                readonly property bool launcher: model.IsLauncher === true
                // This button stands for a pinned application (its launcher, or its first window)
                readonly property bool holdsLauncher: launcher || model.HasLauncher === true
                // Its application is pinned (also another window of one)
                readonly property bool pinnedApp: appId.length > 0 && Shell.taskbarPins.ids.includes(appId)

                objectName: "task:" + (appId.length > 0 ? appId : model.display)
                z: dragHandler.active ? 1 : 0
                opacity: dragHandler.active ? 0.8 : 1
                transform: Translate { x: dragHandler.active ? dragHandler.activeTranslation.x : 0 }
                iconSource: model.decoration
                running: !launcher
                active: model.IsActive === true
                Accessible.name: model.display
                onClicked: {
                    if (launcher) {
                        Shell.launchApp(appId, taskbar)
                        return
                    }
                    const taskIndex = tasksModel.makeModelIndex(index)
                    if (model.IsActive)
                        tasksModel.requestToggleMinimized(taskIndex)
                    else
                        tasksModel.requestActivate(taskIndex)
                    Shell.closeFlyouts()
                }

                TapHandler {
                    acceptedButtons: Qt.MiddleButton
                    onTapped: Shell.launchApp(taskButton.appId, taskbar)
                }

                // Dragged along the taskbar: pinned where it is dropped (dropTarget)
                DragHandler {
                    id: dragHandler

                    enabled: taskButton.appId.length > 0
                    target: null
                    yAxis.enabled: false
                    onActiveChanged: {
                        if (active) {
                            drag.button = taskButton
                            drag.x = taskButton.x + taskButton.width / 2
                            return
                        }
                        const landing = drag.target
                        drag.button = null
                        if (landing)
                            Shell.taskbarPins.pin(taskButton.appId, landing.before)
                    }
                    onActiveTranslationChanged: {
                        if (active)
                            drag.x = taskButton.x + taskButton.width / 2 + activeTranslation.x
                    }
                }

                TapHandler {
                    acceptedButtons: Qt.RightButton
                    onTapped: {
                        const top = taskButton.mapToItem(null, taskButton.width / 2, 0)
                        const app = taskButton.appId.length > 0 ? Apps.app(taskButton.appId) : ({})
                        Shell.openAppMenu({
                            appId: taskButton.appId,
                            name: app.name || taskButton.model.AppName || taskButton.model.display,
                            iconUrl: app.icon || "",
                            windowIds: taskButton.launcher ? [] : (taskButton.model.WinIdList || [])
                        }, top.x, taskbar.screenTop + top.y)
                    }
                }
            }
        }
    }

    // --- Right: system tray and clock ---

    Row {
        anchors.right: parent.right
        anchors.rightMargin: Theme.spacingS
        anchors.verticalCenter: parent.verticalCenter
        spacing: Theme.spacingXS

        // The icons the applications put away (passive) and those the taskbar has no room for, in the
        // overflow; "^" only when there are
        TaskbarButton {
            id: overflowButton

            width: 32
            visible: trayHidden.count > 0
            iconName: "go-up-symbolic"
            iconSize: 14
            tintIcon: true
            active: Shell.trayOverflowOpen
            Accessible.name: qsTr("Show hidden icons")
            onClicked: {
                const at = mapToItem(null, width, 0)
                Shell.toggleTrayOverflow(at.x, taskbar.screenTop + at.y)
            }

            TrayItemsModel {
                id: trayHidden

                excluded: trayOnBar
            }
        }

        // The icons the applications show (active, or needing attention), in the order of the tray, as
        // many as there is room for (those that need attention first)
        Repeater {
            model: TrayItemsModel {
                id: trayOnBar

                filter: TrayItemsModel.Shown
                maximumCount: Shell.trayShownLimit
            }

            // An item around the button: the roles do not hide the button's own properties
            delegate: Item {
                id: trayItem

                required property int itemId
                required property string currentIconSource
                required property bool currentIconIsMask
                required property string overlayIconSource
                required property bool needsAttention
                required property bool hasMenu
                required property bool itemIsMenu
                required property string title
                required property string toolTipTitle
                required property string toolTipText

                anchors.verticalCenter: parent ? parent.verticalCenter : undefined
                width: trayButton.implicitWidth
                height: trayButton.implicitHeight

                TrayIconButton {
                    id: trayButton

                    anchors.fill: parent
                    source: trayItem.currentIconSource
                    isMask: trayItem.currentIconIsMask
                    overlaySource: trayItem.overlayIconSource
                    needsAttention: trayItem.needsAttention
                    hasMenu: trayItem.hasMenu
                    itemIsMenu: trayItem.itemIsMenu
                    highlighted: Shell.trayMenuItemId === trayItem.itemId
                    toolTip: [trayItem.toolTipTitle !== "" ? trayItem.toolTipTitle : trayItem.title, trayItem.toolTipText]
                             .filter(t => t !== "").join("\n")
                    Accessible.name: trayItem.title

                    onActivated: {
                        Shell.closeFlyouts()
                        Tray.activate(trayItem.itemId, 0, 0, taskbar)
                    }
                    onSecondaryActivated: Tray.secondaryActivate(trayItem.itemId, 0, 0, taskbar)
                    onMenuRequested: {
                        const at = mapToItem(null, 0, 0)
                        Shell.openTrayMenu(trayItem.itemId, at.x, taskbar.screenTop + at.y)
                    }
                    onContextMenuRequested: Tray.contextMenu(trayItem.itemId, 0, 0)
                    onScrolled: (delta, horizontal) => Tray.scroll(trayItem.itemId, delta, horizontal)
                }
            }
        }

        // Network, volume and battery: opens quick settings
        SubtleButton {
            id: quickSettingsButton

            height: 40
            highlighted: Shell.activeFlyout === "quickSettings"
            leftPadding: Theme.spacingM
            rightPadding: Theme.spacingM
            Accessible.name: qsTr("Quick settings")
            onClicked: Shell.toggleFlyout("quickSettings")

            contentItem: Row {
                spacing: Theme.spacingM

                LIcon {
                    anchors.verticalCenter: parent.verticalCenter
                    iconName: Shell.airplaneMode ? "network-flightmode-on-symbolic" : Shell.wifiIconName
                }
                LIcon {
                    anchors.verticalCenter: parent.verticalCenter
                    iconName: typeof audioBackend !== "undefined" && audioBackend && audioBackend.prefferedOutputMuted
                          ? "audio-volume-muted-symbolic" : "audio-volume-high-symbolic"
                }
                // A computer without a battery shows none
                LIcon {
                    anchors.verticalCenter: parent.verticalCenter
                    visible: Shell.hasBattery
                    iconName: Shell.batteryIconName
                }
            }
        }

        // Clock: opens the calendar and notifications
        SubtleButton {
            id: clockButton

            height: 40
            highlighted: Shell.activeFlyout === "calendar"
            leftPadding: Theme.spacingM
            rightPadding: Theme.spacingM
            Accessible.name: qsTr("Clock and notifications")
            onClicked: Shell.toggleFlyout("calendar")

            contentItem: RowLayout {
                spacing: Theme.spacingM

                Column {
                    LText {
                        anchors.right: parent.right
                        text: Shell.now.toLocaleTimeString(Qt.locale(), Locale.ShortFormat)
                        font.pixelSize: Theme.fontCaption
                    }
                    LText {
                        anchors.right: parent.right
                        text: Shell.now.toLocaleDateString(Qt.locale(), Locale.ShortFormat)
                        font.pixelSize: Theme.fontCaption
                    }
                }

                // A copy or another job runs: how far all of them are (the details: in the center)
                ProgressRing {
                    implicitWidth: 18
                    implicitHeight: 18
                    thickness: 3
                    visible: jobs.runningCount > 0
                    value: jobs.percent >= 0 ? jobs.percent / 100 : 0.25
                    Accessible.name: jobs.percent >= 0 ? qsTr("Copying, %1 %").arg(jobs.percent) : qsTr("Copying")

                    JobsModel {
                        id: jobs

                        runningOnly: true
                    }

                    // Unknown progress: a quarter that turns
                    RotationAnimator on rotation {
                        running: jobs.runningCount > 0 && jobs.percent < 0
                        from: 0
                        to: 360
                        duration: 1200
                        loops: Animation.Infinite
                    }
                }

                // Quiet: do not disturb is on (by the user or an application)
                LIcon {
                    visible: NotificationCenter.doNotDisturbActive
                    iconName: "notifications-disabled-symbolic"
                    size: 16
                    tint: Theme.textSecondary
                }

                // How many notifications the center has
                Rectangle {
                    implicitWidth: Math.max(20, badge.implicitWidth + Theme.spacingS)
                    implicitHeight: 20
                    radius: 10
                    color: Theme.accent
                    visible: NotificationCenter.count > 0

                    LText {
                        id: badge

                        anchors.centerIn: parent
                        text: NotificationCenter.count > 99 ? "99+" : NotificationCenter.count
                        color: Theme.onAccent
                        font.pixelSize: Theme.fontCaption
                        font.weight: Font.DemiBold
                    }
                }
            }
        }
    }
}
