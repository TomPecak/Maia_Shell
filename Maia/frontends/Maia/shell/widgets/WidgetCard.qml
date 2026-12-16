import QtQuick
import QtQuick.Effects

import Maia.Backend as Maia

import MaiaFrontend

// A widget of the desktop: a card of the grid (WidgetGrid) at its cell, the size of its span. It
// moves and resizes smoothly when its span changes (another style of the widget).
//
// What the card is made of is its material (WidgetMaterial, `colors` for the content): the card of
// iPadOS with the hairline, a gradient, or glass. Glass is the wallpaper behind the card, blurred:
// the wallpaper is drawn in the widgets' window too (grid.backdrop, where the screen shows it), as
// a layer-shell surface cannot see the surfaces below it. A soft shadow sets the card apart. Only
// the card takes the pointer (MaskArea): the rest of the widgets' window lets it through.
Item {
    id: card

    required property WidgetGrid grid
    property int column: 0
    property int row: 0
    property int columns: 1
    property int rows: 1
    property string material: "classic"
    readonly property WidgetMaterial colors: WidgetMaterial { name: card.material }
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
        color: Qt.rgba(0, 0, 0, Theme.dark ? 0.4 : (card.colors.colored ? 0.2 : 0.14))

        Behavior on color { ColorAnimation { duration: 250 } }
    }

    // Glass: the wallpaper under the card, blurred, rounded as the card (a margin around it, so the
    // blur at the edges has wallpaper to take from)
    Item {
        id: glass

        readonly property int margin: 32
        readonly property bool shown: card.material === "glass" && card.grid.backdrop !== null

        x: -margin
        y: -margin
        width: card.width + 2 * margin
        height: card.height + 2 * margin
        opacity: shown ? 1 : 0
        visible: opacity > 0

        Behavior on opacity { NumberAnimation { duration: 250; easing.type: Easing.OutCubic } }

        ShaderEffectSource {
            id: backdrop

            anchors.fill: parent
            sourceItem: card.grid.backdrop
            // In the backdrop's coordinates (it lies in the same window as the grid)
            sourceRect: Qt.rect(card.grid.x + card.x - card.grid.backdrop.x - glass.margin,
                                card.grid.y + card.y - card.grid.backdrop.y - glass.margin, glass.width, glass.height)
            live: glass.visible
            visible: false
        }

        Item {
            id: roundMask

            anchors.fill: parent
            layer.enabled: true
            visible: false

            Rectangle {
                x: glass.margin
                y: glass.margin
                width: card.width
                height: card.height
                radius: card.grid.radius
            }
        }

        MultiEffect {
            anchors.fill: parent
            source: backdrop
            autoPaddingEnabled: false
            blurEnabled: true
            blur: 1.0
            blurMax: 48
            saturation: 0.35
            maskEnabled: true
            maskSource: roundMask
        }
    }

    Rectangle {
        id: plate

        anchors.fill: parent
        radius: card.grid.radius
        border.width: 1
        border.color: card.colors.hairline
        clip: true
        gradient: Gradient {
            GradientStop {
                position: 0
                color: card.colors.top

                Behavior on color { ColorAnimation { duration: 250 } }
            }
            GradientStop {
                position: 1
                color: card.colors.bottom

                Behavior on color { ColorAnimation { duration: 250 } }
            }
        }

        Behavior on border.color { ColorAnimation { duration: 250 } }
    }

    HoverHandler {
        id: hover
    }

    // The card takes the pointer, the rest of its window lets it through
    Maia.MaskArea {
        anchors.fill: parent
    }
}
