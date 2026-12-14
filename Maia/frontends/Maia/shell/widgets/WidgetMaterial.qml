import QtQuick

import MaiaFrontend

// What a widget is made of: its background and the colors on it. The plain card of the system, or
// a material that plays with the wallpaper (Big Sur's warm oranges, pinks and purples):
// - classic: the card of iPadOS, white or the elevated grey of the dark mode;
// - inverse: the same card in the other mode (dark in the light mode, white in the dark one);
// - glass: the wallpaper itself, blurred, behind a thin tint (WidgetCard draws it);
// - sunset: a gradient of the wallpaper's own orange and pink;
// - night: deep indigo to plum, the wallpaper's darks, with its orange as the accent;
// - ocean: the blue across the color wheel from the wallpaper, calm against its warmth.
// On the colored materials the controls are frosted white, not black and white.
QtObject {
    id: material

    property string name: "classic"

    readonly property var names: ["classic", "inverse", "glass", "sunset", "night", "ocean"]
    readonly property bool colored: name !== "classic" && name !== "inverse"
    // The plain cards (classic, inverse): their mode, and the system's colors in it (Theme's tokens
    // of either mode)
    readonly property bool plainDark: name === "inverse" ? !Theme.dark : Theme.dark
    readonly property color plainCard: plainDark ? "#1c1c1e" : "#ffffff"
    readonly property color plainLabel: plainDark ? "#ffffff" : "#000000"
    readonly property color plainSecondary: plainDark ? Qt.rgba(235 / 255, 235 / 255, 245 / 255, 0.6) : Qt.rgba(60 / 255, 60 / 255, 67 / 255, 0.6)
    readonly property color plainTertiary: plainDark ? Qt.rgba(235 / 255, 235 / 255, 245 / 255, 0.3) : Qt.rgba(60 / 255, 60 / 255, 67 / 255, 0.3)
    readonly property color plainFill: plainDark ? Qt.rgba(118 / 255, 118 / 255, 128 / 255, 0.24) : Qt.rgba(118 / 255, 118 / 255, 128 / 255, 0.12)
    readonly property color plainButton: plainDark ? Qt.rgba(120 / 255, 120 / 255, 128 / 255, 0.32) : Qt.rgba(120 / 255, 120 / 255, 128 / 255, 0.16)
    readonly property color plainButtonHover: plainDark ? Qt.rgba(120 / 255, 120 / 255, 128 / 255, 0.46) : Qt.rgba(120 / 255, 120 / 255, 128 / 255, 0.28)
    readonly property color plainHairline: plainDark ? Qt.rgba(1, 1, 1, 0.08) : Qt.rgba(0, 0, 0, 0.06)
    readonly property color plainRed: plainDark ? "#ff453a" : "#ff3b30"
    readonly property color plainOrange: plainDark ? "#ff9f0a" : "#ff9500"

    // The background: a gradient from top to bottom (glass and classic: one color)
    readonly property color top: {
        switch (name) {
        case "sunset": return "#ffa24c"
        case "night": return "#3a2f86"
        case "ocean": return "#3ab4f2"
        case "glass": return Theme.dark ? Qt.rgba(0, 0, 0, 0.30) : Qt.rgba(0, 0, 0, 0.10)
        default: return plainCard
        }
    }
    readonly property color bottom: {
        switch (name) {
        case "sunset": return "#f0436f"
        case "night": return "#1a1238"
        case "ocean": return "#2758d8"
        case "glass": return Theme.dark ? Qt.rgba(0, 0, 0, 0.42) : Qt.rgba(0, 0, 0, 0.20)
        default: return plainCard
        }
    }

    // Text: the main one, the secondary one, an accent (the day, a marker)
    readonly property color text: colored ? "#ffffff" : plainLabel
    readonly property color secondary: colored ? Qt.rgba(1, 1, 1, 0.74) : plainSecondary
    readonly property color faint: colored ? Qt.rgba(1, 1, 1, 0.38) : plainTertiary
    readonly property color accent: {
        switch (name) {
        case "sunset": return "#fff1b8"
        case "night": return "#ffa53d"
        case "ocean": return "#ffd85e"
        case "glass": return "#ffe27a"
        default: return plainRed
        }
    }

    // A clock face: its dial, its hands and its second hand
    readonly property color dial: colored ? Qt.rgba(1, 1, 1, name === "night" ? 0.08 : 0.16) : plainFill
    readonly property color hands: text
    readonly property color secondHand: {
        switch (name) {
        case "sunset": return "#4a1d6b"
        case "night": return "#ffa53d"
        case "ocean": return "#ffb340"
        case "glass": return "#ffe27a"
        default: return plainOrange
        }
    }

    // The round buttons on it and their glyphs
    readonly property color button: colored ? Qt.rgba(1, 1, 1, 0.22) : plainButton
    readonly property color buttonHover: colored ? Qt.rgba(1, 1, 1, 0.34) : plainButtonHover
    readonly property color glyph: text
    readonly property color hairline: colored ? Qt.rgba(1, 1, 1, 0.22) : plainHairline
}
