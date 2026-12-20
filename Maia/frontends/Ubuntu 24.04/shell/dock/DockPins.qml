import Maia.Apps

// The applications pinned to the dock ("Pin to Dash"): Ubuntu's own list of the apps service
// (scope Frontend; the frontend names itself for now, TODO.md item 9), kept across sessions. The
// dock and the app launcher each make one; they share the list. The defaults start it only once:
// after that the user's choice is kept.
PinnedApps {
    scope: PinnedApps.Frontend
    frontend: "org.maia.ubuntu"
    panel: "dock"
    defaults: [
        "org.maia.files.desktop",
        ["firefox.desktop", "firefox_firefox.desktop", "org.mozilla.firefox.desktop"],
        "org.maia.settings.desktop"
    ]
}
