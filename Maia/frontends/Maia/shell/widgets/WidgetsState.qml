import QtQuick
import QtCore

// What the widgets of the desktop remember between sessions: the clock's style and material.
//
// The only place that knows how it is stored (as DockState): QtCore Settings, the [MaiaWidgets]
// group of ~/.config/maia/<version>/maia.conf; later the settings service (TODO.md). An unknown or
// missing name is the first one.
QtObject {
    id: state

    readonly property var clockStyles: ["analog", "digital", "calendar", "stacked", "ring", "wide"]
    readonly property var clockMaterials: ["classic", "inverse", "glass", "sunset", "night", "ocean"]
    readonly property string clockStyle: clockStyles.includes(settings.clockStyle) ? settings.clockStyle : clockStyles[0]
    readonly property string clockMaterial: clockMaterials.includes(settings.clockMaterial) ? settings.clockMaterial : clockMaterials[0]

    function setClockStyle(style) {
        if (clockStyles.includes(style))
            settings.clockStyle = style
    }

    function setClockMaterial(material) {
        if (clockMaterials.includes(material))
            settings.clockMaterial = material
    }

    property Settings settings: Settings {
        category: "MaiaWidgets"

        property string clockStyle: "analog"
        property string clockMaterial: "classic"
    }
}
