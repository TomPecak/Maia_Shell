import QtQuick
import QtCore

// What the widgets of the desktop remember between sessions: for now the clock's style.
//
// The only place that knows how it is stored (as DockState): QtCore Settings, the [MaiaWidgets]
// group of ~/.config/maia/<version>/maia.conf; later the settings service (TODO.md).
QtObject {
    id: state

    // "analog", "digital", "calendar" or "wide"; an unknown or missing name is the first one
    readonly property string clockStyle: clockStyles.includes(settings.clockStyle) ? settings.clockStyle : clockStyles[0]
    readonly property var clockStyles: ["analog", "digital", "calendar", "wide"]

    function setClockStyle(style) {
        if (clockStyles.includes(style))
            settings.clockStyle = style
    }

    property Settings settings: Settings {
        category: "MaiaWidgets"

        property string clockStyle: "analog"
    }
}
