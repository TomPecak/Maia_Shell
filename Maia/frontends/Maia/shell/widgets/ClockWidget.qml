import QtQuick
import QtQuick.Shapes
import org.kde.kirigami as Kirigami

import MaiaFrontend

// The clock of the desktop. Its style is how it tells the time, after iPadOS's widgets and StandBy:
// - analog (small): the Clock widget's face, the day under the middle;
// - digital (small): the day, large digits, the date;
// - calendar (small): the Calendar widget's day in color, the date large, the month and the time;
// - stacked (small): StandBy's big digits, the hours over the minutes, the minutes in color;
// - ring (small): the hour as a ring that fills, the time in it;
// - wide (two units): the face and, beside it, the day, the time and the date.
// Its material is what the card is made of (WidgetMaterial: classic, glass, sunset, night, ocean).
// Under the pointer two round buttons at the corner switch them: a swatch of the next material and
// the next style; dots show which style it is (as the pages of a Smart Stack). Both are remembered
// (WidgetsState).
WidgetCard {
    id: widget

    required property WidgetsState widgetsState
    readonly property string style: widgetsState.clockStyle
    readonly property var styles: widgetsState.clockStyles
    readonly property int padding: 16

    readonly property date now: clock.now
    readonly property string time: Qt.formatTime(now, "HH:mm")
    readonly property string weekday: capitalized(now.toLocaleDateString(Qt.locale(), "dddd"))
    readonly property string date: now.toLocaleDateString(Qt.locale(), "d MMMM")

    function capitalized(text) {
        return text.length > 0 ? text.charAt(0).toUpperCase() + text.slice(1) : text
    }

    function nextStyle() {
        widgetsState.setClockStyle(styles[(styles.indexOf(style) + 1) % styles.length])
    }

    function nextMaterial() {
        widgetsState.setClockMaterial(nextMaterialName)
    }

    readonly property string nextMaterialName: colors.names[(colors.names.indexOf(material) + 1) % colors.names.length]

    material: widgetsState.clockMaterial
    // A small widget in the right column; the wide one across both
    column: style === "wide" ? 0 : 1
    columns: style === "wide" ? 2 : 1
    Accessible.role: Accessible.StaticText
    Accessible.name: weekday + ", " + date + ", " + time

    WallClock {
        id: clock

        // Only the faces with the second hand tick every second
        seconds: widget.style === "analog" || widget.style === "wide"
    }

    // --- The styles: each fades in when chosen, the others out ---

    Style {
        name: "analog"

        Face {
            anchors.fill: parent
            anchors.margins: 12
            caption: widget.now.toLocaleDateString(Qt.locale(), "ddd").toUpperCase()
        }
    }

    Style {
        name: "digital"

        Column {
            x: widget.padding
            y: widget.padding
            width: parent.width - 2 * widget.padding

            WidgetText {
                width: parent.width
                text: widget.weekday
                color: widget.colors.secondary
                font.pixelSize: 15
                font.weight: Font.DemiBold
            }
            WidgetText {
                text: widget.time
                color: widget.colors.text
                font.pixelSize: 50
                font.weight: Font.Bold
                font.features: ({ "tnum": 1 })
            }
        }

        WidgetText {
            x: widget.padding
            anchors.bottom: parent.bottom
            anchors.bottomMargin: widget.padding
            width: parent.width - 2 * widget.padding
            text: widget.date
            color: widget.colors.text
            font.pixelSize: 15
            font.weight: Font.DemiBold
        }
    }

    Style {
        name: "calendar"

        WidgetText {
            x: widget.padding
            y: widget.padding
            width: parent.width - 2 * widget.padding
            text: widget.weekday.toUpperCase()
            color: widget.colors.accent
            font.pixelSize: 13
            font.weight: Font.Bold
            font.letterSpacing: 0.5
        }
        WidgetText {
            x: widget.padding - 2
            y: widget.padding + 14
            text: widget.now.getDate()
            color: widget.colors.text
            font.pixelSize: 68
            font.weight: Font.Normal
            font.features: ({ "tnum": 1 })
        }
        WidgetText {
            x: widget.padding
            anchors.bottom: parent.bottom
            anchors.bottomMargin: widget.padding
            width: parent.width - 2 * widget.padding
            // The month on its own ("Grudzień", not the "grudnia" of a date)
            text: widget.capitalized(Qt.locale().standaloneMonthName(widget.now.getMonth(), Locale.LongFormat)) + " · " + widget.time
            color: widget.colors.secondary
            font.pixelSize: 13
            font.weight: Font.DemiBold
            font.features: ({ "tnum": 1 })
        }
    }

    Style {
        name: "stacked"

        Column {
            anchors.centerIn: parent
            spacing: -14

            WidgetText {
                anchors.horizontalCenter: parent.horizontalCenter
                text: Qt.formatTime(widget.now, "HH")
                color: widget.colors.text
                font.pixelSize: 64
                font.weight: Font.Black
                font.features: ({ "tnum": 1 })
            }
            WidgetText {
                anchors.horizontalCenter: parent.horizontalCenter
                text: Qt.formatTime(widget.now, "mm")
                color: widget.colors.secondHand
                font.pixelSize: 64
                font.weight: Font.Black
                font.features: ({ "tnum": 1 })
            }
        }
    }

    Style {
        name: "ring"

        Item {
            id: ring

            readonly property real thickness: 10
            readonly property real radius: (Math.min(width, height) - thickness) / 2
            // The hour so far; the ring turns on smoothly when a minute ends
            property real progress: (widget.now.getMinutes() + widget.now.getSeconds() / 60) / 60

            anchors.fill: parent
            anchors.margins: 14

            Behavior on progress { NumberAnimation { duration: 600; easing.type: Easing.OutCubic } }

            Shape {
                anchors.fill: parent
                preferredRendererType: Shape.CurveRenderer

                ShapePath {
                    strokeColor: widget.colors.dial
                    strokeWidth: ring.thickness
                    fillColor: "transparent"
                    capStyle: ShapePath.RoundCap

                    PathAngleArc {
                        centerX: ring.width / 2
                        centerY: ring.height / 2
                        radiusX: ring.radius
                        radiusY: ring.radius
                        startAngle: 0
                        sweepAngle: 360
                    }
                }
                ShapePath {
                    strokeColor: widget.colors.secondHand
                    strokeWidth: ring.thickness
                    fillColor: "transparent"
                    capStyle: ShapePath.RoundCap

                    PathAngleArc {
                        centerX: ring.width / 2
                        centerY: ring.height / 2
                        radiusX: ring.radius
                        radiusY: ring.radius
                        startAngle: -90
                        sweepAngle: Math.max(0.5, ring.progress * 360)
                    }
                }
            }

            Column {
                anchors.centerIn: parent
                spacing: 0

                WidgetText {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: widget.time
                    color: widget.colors.text
                    font.pixelSize: 30
                    font.weight: Font.Bold
                    font.features: ({ "tnum": 1 })
                }
                WidgetText {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: widget.now.toLocaleDateString(Qt.locale(), "ddd d").toUpperCase()
                    color: widget.colors.secondary
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                    font.letterSpacing: 0.5
                }
            }
        }
    }

    Style {
        name: "wide"

        Face {
            id: wideFace

            x: 12
            y: 12
            width: parent.height - 24
            height: width
        }

        Column {
            anchors.left: wideFace.right
            anchors.leftMargin: widget.padding
            anchors.right: parent.right
            anchors.rightMargin: widget.padding
            anchors.verticalCenter: parent.verticalCenter
            spacing: 2

            WidgetText {
                width: parent.width
                text: widget.weekday.toUpperCase()
                color: widget.colors.accent
                font.pixelSize: 13
                font.weight: Font.Bold
                font.letterSpacing: 0.5
            }
            WidgetText {
                text: widget.time
                color: widget.colors.text
                font.pixelSize: 46
                font.weight: Font.Bold
                font.features: ({ "tnum": 1 })
            }
            WidgetText {
                width: parent.width
                text: widget.date + " " + widget.now.getFullYear()
                color: widget.colors.secondary
                font.pixelSize: 15
                font.weight: Font.DemiBold
            }
        }
    }

    // --- Switching: the material and the style ---

    Row {
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.margins: 8
        spacing: 6
        opacity: widget.hovered ? 1 : 0
        visible: opacity > 0

        Behavior on opacity { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }

        // The next material: a swatch of it
        RoundButton {
            objectName: "materialButton"
            Accessible.name: qsTr("Next widget color")
            onClicked: widget.nextMaterial()

            WidgetMaterial {
                id: nextLook

                name: widget.nextMaterialName
            }

            Rectangle {
                anchors.centerIn: parent
                width: 16
                height: 16
                radius: 8
                border.width: 1.5
                border.color: widget.colors.glyph
                gradient: Gradient {
                    GradientStop { position: 0; color: nextLook.name === "glass" ? Qt.rgba(1, 1, 1, 0.35) : nextLook.top }
                    GradientStop { position: 1; color: nextLook.name === "glass" ? Qt.rgba(1, 1, 1, 0.15) : nextLook.bottom }
                }
            }
        }

        // The next style
        RoundButton {
            objectName: "styleButton"
            Accessible.name: qsTr("Next clock style")
            onClicked: widget.nextStyle()

            Kirigami.Icon {
                anchors.centerIn: parent
                width: 14
                height: 14
                source: Qt.resolvedUrl("../../assets/icons/go-next-symbolic.svg")
                isMask: true
                color: widget.colors.glyph
            }
        }
    }

    // Which style it is: a dot each, the current one bright
    Row {
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 6
        anchors.horizontalCenter: parent.horizontalCenter
        spacing: 5
        opacity: widget.hovered ? 1 : 0
        visible: opacity > 0

        Behavior on opacity { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }

        Repeater {
            model: widget.styles

            delegate: Rectangle {
                required property string modelData

                width: 5
                height: 5
                radius: 2.5
                color: modelData === widget.style ? widget.colors.text : widget.colors.faint

                Behavior on color { ColorAnimation { duration: 180 } }
            }
        }
    }

    // --- Building blocks ---

    // The clock face in the widget's colors
    component Face: ClockFace {
        time: widget.now
        dialColor: widget.colors.dial
        inkColor: widget.colors.hands
        captionColor: widget.colors.secondary
        secondColor: widget.colors.secondHand
        holeColor: widget.colors.colored ? widget.colors.top : Theme.card
    }

    // A style's content: shown while it is the chosen one; the new one settles in from a little
    // smaller as the old one fades
    component Style: Item {
        id: styleItem

        required property string name
        readonly property bool current: widget.style === name

        anchors.fill: parent
        opacity: current ? 1 : 0
        scale: current ? 1 : 0.96
        visible: opacity > 0

        Behavior on opacity { NumberAnimation { duration: styleItem.current ? 260 : 140; easing.type: Easing.OutCubic } }
        Behavior on scale { NumberAnimation { duration: 260; easing.type: Easing.OutCubic } }
    }

    // A round button at the corner: frosted white on a colored material
    component RoundButton: Rectangle {
        id: button

        signal clicked()

        width: 28
        height: 28
        radius: 14
        color: buttonArea.containsMouse ? widget.colors.buttonHover : widget.colors.button
        scale: buttonArea.pressed ? 0.88 : 1
        Accessible.role: Accessible.Button
        Accessible.onPressAction: button.clicked()

        Behavior on scale { NumberAnimation { duration: 120; easing.type: Easing.OutCubic } }
        Behavior on color { ColorAnimation { duration: 120 } }

        MouseArea {
            id: buttonArea

            anchors.fill: parent
            hoverEnabled: true
            onClicked: button.clicked()
        }
    }
}
