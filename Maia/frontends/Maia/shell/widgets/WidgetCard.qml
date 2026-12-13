import QtQuick
import QtQuick.Effects

import MaiaFrontend

// A widget of the desktop: a card of the grid (WidgetGrid) at its cell, the size of its span. It
// moves and resizes smoothly when its span changes (another style of the widget).
//
// The card is the systemBackground of iPadOS (white, in the dark the elevated grey) with the
// hairline and a soft shadow that sets it apart from the wallpaper; its content goes inside.
Item {
    id: card

    required property WidgetGrid grid
    property int column: 0
    property int row: 0
    property int columns: 1
    property int rows: 1
    // The pointer is over the card (its controls show)
    readonly property alias hovered: hover.hovered
    default property alias content: plate.data

    x: grid.cellAt(column)
    y: grid.cellAt(row)
    width: grid.span(columns)
    height: grid.span(rows)

    Behavior on x { NumberAnimation { duration: 300; easing.type: Easing.OutCubic } }
    Behavior on y { NumberAnimation { duration: 300; easing.type: Easing.OutCubic } }
    Behavior on width { NumberAnimation { duration: 300; easing.type: Easing.OutCubic } }
    Behavior on height { NumberAnimation { duration: 300; easing.type: Easing.OutCubic } }

    RectangularShadow {
        anchors.fill: plate
        radius: plate.radius
        offset.y: 4
        blur: 20
        color: Qt.rgba(0, 0, 0, Theme.dark ? 0.4 : 0.14)
    }

    Rectangle {
        id: plate

        anchors.fill: parent
        radius: card.grid.radius
        color: Theme.card
        border.width: 1
        border.color: Theme.hairline
        clip: true

        Behavior on color { ColorAnimation { duration: Theme.modeChangeDuration } }
    }

    HoverHandler {
        id: hover
    }
}
