pragma Singleton

import QtQuick

import Maia.Apps
import Maia.Network as Network
import Maia.Power as PowerModule

// Shared state of the Lumen shell: which flyout is open, the current time, the user
// and the actions triggered from the UI. All windows of the frontend run in one process,
// so they share this object directly.
QtObject {
    id: shell

    // --- Flyouts ---

    // Name of the open flyout: "start", "calendar", "quickSettings", "widgets" or "" (none)
    property string activeFlyout: ""

    function toggleFlyout(name) {
        closeDesktopMenu()
        closeTray()
        activeFlyout = activeFlyout === name ? "" : name
    }

    function closeFlyouts() {
        activeFlyout = ""
        closeTray()
    }

    // --- System tray: the hidden icons and the menu of an item (TrayPopupWindow) ---

    property bool trayOverflowOpen: false
    // How many icons the taskbar has room for (TaskbarWindow): the rest are in the overflow
    property int trayShownLimit: -1
    // Where the overflow opens: the right end of the "^" button, in the coordinates of the screen
    property point trayOverflowPosition: Qt.point(0, 0)
    // The item whose menu is open (0: none), and where: the top left of its button on the screen
    property int trayMenuItemId: 0
    property point trayMenuPosition: Qt.point(0, 0)

    // Emitted on every request, also for the item whose menu is already open (it closes)
    signal trayMenuRequested()

    function toggleTrayOverflow(x, y) {
        const open = !trayOverflowOpen
        activeFlyout = ""
        closeDesktopMenu()
        trayMenuItemId = 0
        trayOverflowPosition = Qt.point(x, y)
        trayOverflowOpen = open
    }

    function openTrayMenu(itemId, x, y) {
        activeFlyout = ""
        closeDesktopMenu()
        const same = trayMenuItemId === itemId
        trayMenuItemId = 0
        if (same)
            return
        trayMenuPosition = Qt.point(x, y)
        trayMenuItemId = itemId
        trayMenuRequested()
    }

    function closeTray() {
        trayOverflowOpen = false
        trayMenuItemId = 0
    }

    // --- Pinned applications ---

    // The applications pinned to the taskbar and to the start menu: two lists of the apps service,
    // kept across sessions and the same in every window of the shell. The defaults start a list
    // only once: after that the user's choice is kept.
    //
    // The taskbar's is the global list "dock" (scope Global): the one the Maia frontend's dock
    // shows too, so the pinned applications stay when the frontend changes.
    readonly property PinnedApps taskbarPins: PinnedApps {
        scope: PinnedApps.Global
        panel: "dock"
        defaults: [
            "org.maia.files.desktop",
            ["firefox.desktop", "firefox_firefox.desktop", "org.mozilla.firefox.desktop"],
            "org.maia.settings.desktop"
        ]
    }

    // The start menu's is Lumen's own (scope Frontend; Lumen names itself for now, TODO.md item 9)
    readonly property PinnedApps startPins: PinnedApps {
        scope: PinnedApps.Frontend
        frontend: "org.maia.lumen"
        panel: "startMenu"
        defaults: [
            "org.maia.files.desktop",
            ["firefox.desktop", "firefox_firefox.desktop", "org.mozilla.firefox.desktop"],
            "org.kde.konsole.desktop",
            "org.kde.kate.desktop",
            "org.kde.discover.desktop",
            "org.maia.settings.desktop",
            ["org.kde.kcalc.desktop", "org.kde.kalk.desktop"],
            "org.kde.spectacle.desktop",
            "org.kde.okular.desktop",
            "org.kde.gwenview.desktop",
            "org.kde.elisa.desktop",
            "org.kde.plasma-systemmonitor.desktop"
        ]
    }

    // Pins an application to the end of a list, or unpins it
    function togglePin(pins, appId) {
        if (!appId)
            return
        const report = error => {
            if (error.length > 0)
                console.warn("[Lumen] " + appId + ": " + error)
        }
        if (pins.ids.includes(appId))
            pins.unpin(appId, report)
        else
            pins.pin(appId, "", report)
    }

    // --- Context menu of a taskbar button ---

    // The application of the menu: { appId ("" for an application not known), name, iconUrl,
    // windowIds (none: pinned, not running) }; null while closed
    property var appMenu: null
    // Where the menu opens: the button's top centre, in the coordinates of the screen
    property point appMenuPosition: Qt.point(0, 0)

    // Emitted on every request, also when the menu is already open (it moves to the button)
    signal appMenuRequested()
    // "Close window": the taskbar closes the windows of the row that has the first of these
    signal closeTaskRequested(var windowIds)

    function openAppMenu(entry, x, y) {
        closeFlyouts()
        closeTray()
        closeDesktopMenu()
        appMenuPosition = Qt.point(x, y)
        appMenu = entry
        appMenuRequested()
    }

    function closeAppMenu() {
        appMenu = null
    }

    // --- Desktop context menu ---

    property bool desktopMenuOpen: false
    // Position of the right click, in the coordinates of the screen
    property point desktopMenuPosition: Qt.point(0, 0)

    // Emitted on every request, also when the menu is already open (it moves to the new position)
    signal desktopMenuRequested()

    // Opens the menu at the given position, closes the open flyout
    function openDesktopMenu(x, y) {
        closeFlyouts()
        closeTray()
        desktopMenuPosition = Qt.point(x, y)
        desktopMenuOpen = true
        desktopMenuRequested()
    }

    function closeDesktopMenu() {
        desktopMenuOpen = false
    }

    // --- Time ---

    property date now: new Date()

    property Timer clockTimer: Timer {
        interval: 1000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: shell.now = new Date()
    }

    // Greeting for the current part of the day
    readonly property string greeting: {
        const hour = now.getHours()
        if (hour < 5)
            return qsTr("Good night")
        if (hour < 12)
            return qsTr("Good morning")
        if (hour < 18)
            return qsTr("Good afternoon")
        return qsTr("Good evening")
    }

    // --- User ---

    // User name taken from the home directory (HOME is set by the Maia backend)
    readonly property string userName: {
        const home = typeof HOME !== "undefined" ? String(HOME) : ""
        const name = home.split("/").filter(part => part.length > 0).pop()
        return name ? name.charAt(0).toUpperCase() + name.slice(1) : qsTr("User")
    }
    readonly property string userInitials: userName.slice(0, 1)

    // --- Applications ---

    // Starts an application, by its desktop entry id ("org.kde.kate.desktop"), and closes the open
    // flyout. Through the apps service: the session starts it, in the session's environment, with
    // the activation token of `window` (the window of the click: the application may come to the
    // front), and ends it gracefully at logout.
    function launchApp(appId, window) {
        if (!appId)
            return
        Apps.launch(appId, [], window || null, error => {
            if (error.length > 0)
                console.warn("[Lumen] " + appId + ": " + error)
        })
        closeFlyouts()
    }

    // Opens a file, a folder or a URL with the default application of its type (the apps service)
    function openUrl(url, window) {
        if (!url)
            return
        Apps.open([url], window || null, error => {
            if (error.length > 0)
                console.warn("[Lumen] " + url + ": " + error)
        })
    }

    // Runs a command line through the Maia backend and closes the open flyout: Maia's own programs
    // with options ("maia-settings --page power"). Applications go through launchApp().
    function launch(command) {
        if (command && typeof backend !== "undefined" && backend)
            backend.runCommand(command)
        closeFlyouts()
    }

    // --- Session and power ---

    // Maia's session (Session of Maia.Session, the session service), set by shell/Main.qml. This
    // module is imported by app faces too (Maia Settings), and only the shell ends the session.
    property var session: null

    // Which power actions the system offers (systemd-logind); the power menu shows only these
    readonly property bool canSuspend: session ? session.canSuspend : false
    readonly property bool canReboot: session ? session.canReboot : false
    readonly property bool canPowerOff: session ? session.canPowerOff : false

    // action: "logout", "suspend", "reboot" or "shutdown". The session service carries it out; in
    // a nested development session the power actions are only logged (its fake logind).
    function powerAction(action) {
        closeFlyouts()
        if (!session)
            console.warn("[Lumen] no session manager for", action)
        switch (action) {
        case "logout":
            if (session) session.logout()
            break
        case "suspend":
            if (session) session.suspend()
            break
        case "reboot":
            if (session) session.reboot()
            break
        case "shutdown":
            if (session) session.powerOff()
            break
        default:
            console.warn("[Lumen] unknown power action:", action)
        }
    }

    // --- Wi-Fi (the Maia network service) ---

    // One for the whole shell: the tile, the tray icon and the network list read it
    readonly property Network.WifiStatus wifi: Network.WifiStatus {}

    // Password requests of NetworkManager: Lumen asks inline, in the network list of quick
    // settings (as Windows 11). A request that comes while quick settings are closed (e.g. a saved
    // password was refused) opens them on the Wi-Fi page.
    readonly property Network.SecretPrompt wifiPrompt: Network.SecretPrompt {
        active: true
        onPendingChanged: {
            if (pending) {
                shell.quickSettingsPage = "wifi"
                if (shell.activeFlyout !== "quickSettings")
                    shell.toggleFlyout("quickSettings")
            }
        }
    }

    // The page quick settings show: "main" or "wifi" (back to main when they close)
    property string quickSettingsPage: "main"

    onActiveFlyoutChanged: {
        if (activeFlyout !== "quickSettings" && !wifiPrompt.pending)
            quickSettingsPage = "main"
    }

    // The tray icon of Wi-Fi: off, connecting, hotspot, or the signal of the connected network
    readonly property string wifiIconName: {
        if (!wifi.available || !wifi.enabled || !wifi.hasDevice)
            return "network-wireless-disconnected-symbolic"
        if (wifi.connecting)
            return "network-wireless-acquiring-symbolic"
        if (wifi.hotspot)
            return "network-wireless-hotspot-symbolic"
        if (!wifi.connected)
            return "network-wireless-signal-none-symbolic"
        return "network-wireless-signal-" + ["none", "weak", "ok", "good", "excellent"][wifi.signalLevel] + "-symbolic"
    }

    // --- The battery and the screen (the Maia power service) ---

    readonly property bool hasBattery: PowerModule.Power.hasBattery
    readonly property int batteryPercent: Math.round(PowerModule.Power.batteryPercentage)
    readonly property bool batteryCharging: PowerModule.Power.charging
    // The shipped Breeze glyphs (assets/icons): battery-080-symbolic, battery-030-charging-symbolic, …
    readonly property string batteryIconName: {
        if (!hasBattery)
            return ""
        if (PowerModule.Power.batteryState === PowerModule.Power.Full)
            return "battery-full-charged-symbolic"
        const level = Math.max(0, Math.min(100, Math.round(PowerModule.Power.batteryPercentage / 10) * 10))
        return "battery-" + ("00" + level).slice(-3) + (batteryCharging ? "-charging" : "") + "-symbolic"
    }
    // "2 h 15 min left", "45 min to full", or "" when unknown
    readonly property string batteryTime: {
        const seconds = batteryCharging ? PowerModule.Power.timeToFull : PowerModule.Power.timeToEmpty
        if (!hasBattery || seconds <= 0)
            return ""
        const hours = Math.floor(seconds / 3600)
        const minutes = Math.round((seconds % 3600) / 60)
        const span = hours > 0 ? qsTr("%1 h %2 min").arg(hours).arg(minutes) : qsTr("%1 min").arg(minutes)
        return batteryCharging ? qsTr("%1 to full").arg(span) : qsTr("%1 left").arg(span)
    }

    // 0..1 of the built-in screen; setting it changes the screen (dragging is thinned out by Maia.Power)
    readonly property bool hasBrightness: PowerModule.Power.brightnessAvailable
    readonly property real brightness: PowerModule.Power.brightness
    function setBrightness(value) {
        PowerModule.Power.brightness = value
    }

    // --- Quick settings (mock state, not connected to the system yet) ---
    property bool bluetoothEnabled: false
    property bool airplaneMode: false
    property bool nightLight: false
}
