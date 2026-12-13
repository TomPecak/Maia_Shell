import QtQuick
import org.kde.kirigami as Kirigami

import MaiaFrontend

// The clock of the desktop in one of four styles, after iPadOS's widgets:
// - analog (small): the Clock widget's face, the day under the middle;
// - digital (small): the day, large digits, the date;
// - calendar (small): the Calendar widget's day in red, the date large, the month and the time;
// - wide (two units): the face and, beside it, the day, the time and the date.
// Under the pointer a round button at the corner switches to the next style and dots show which
// one it is (as the pages of a Smart Stack); the style is remembered (WidgetsState).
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

    function next() {
        widgetsState.setClockStyle(styles[(styles.indexOf(style) + 1) % styles.length])
    }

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

        ClockFace {
            anchors.fill: parent
            anchors.margins: 12
            time: widget.now
            caption: widget.now.toLocaleDateString(Qt.locale(), "ddd").toUpperCase()
        }
    }

    Style {
        name: "digital"

        Column {
            x: widget.padding
            y: widget.padding
            width: parent.width - 2 * widget.padding
            spacing: 0

            Text {
                width: parent.width
                text: widget.weekday
                color: Theme.secondaryLabel
                font.pixelSize: 15
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }
            Text {
                text: widget.time
                color: Theme.label
                font.pixelSize: 50
                font.weight: Font.Bold
                font.features: ({ "tnum": 1 })
            }
        }

        Text {
            x: widget.padding
            anchors.bottom: parent.bottom
            anchors.bottomMargin: widget.padding
            width: parent.width - 2 * widget.padding
            text: widget.date
            color: Theme.label
            font.pixelSize: 15
            font.weight: Font.DemiBold
            elide: Text.ElideRight
        }
    }

    Style {
        name: "calendar"

        Text {
            x: widget.padding
            y: widget.padding
            width: parent.width - 2 * widget.padding
            text: widget.weekday.toUpperCase()
            color: Theme.red
            font.pixelSize: 13
            font.weight: Font.Bold
            font.letterSpacing: 0.5
            elide: Text.ElideRight
        }
        Text {
            x: widget.padding - 2
            y: widget.padding + 14
            text: widget.now.getDate()
            color: Theme.label
            font.pixelSize: 68
            font.weight: Font.Normal
            font.features: ({ "tnum": 1 })
        }
        Text {
            x: widget.padding
            anchors.bottom: parent.bottom
            anchors.bottomMargin: widget.padding
            width: parent.width - 2 * widget.padding
            // The month on its own ("Grudzień", not the "grudnia" of a date)
            text: widget.capitalized(Qt.locale().standaloneMonthName(widget.now.getMonth(), Locale.LongFormat)) + " · " + widget.time
            color: Theme.secondaryLabel
            font.pixelSize: 13
            font.weight: Font.DemiBold
            font.features: ({ "tnum": 1 })
            elide: Text.ElideRight
        }
    }

    Style {
        name: "wide"

        ClockFace {
            id: wideFace

            x: 12
            y: 12
            width: parent.height - 24
            height: width
            time: widget.now
        }

        Column {
            anchors.left: wideFace.right
            anchors.leftMargin: widget.padding
            anchors.right: parent.right
            anchors.rightMargin: widget.padding
            anchors.verticalCenter: parent.verticalCenter
            spacing: 2

            Text {
                width: parent.width
                text: widget.weekday.toUpperCase()
                color: Theme.red
                font.pixelSize: 13
                font.weight: Font.Bold
                font.letterSpacing: 0.5
                elide: Text.ElideRight
            }
            Text {
                text: widget.time
                color: Theme.label
                font.pixelSize: 46
                font.weight: Font.Bold
                font.features: ({ "tnum": 1 })
            }
            Text {
                width: parent.width
                text: widget.date + " " + widget.now.getFullYear()
                color: Theme.secondaryLabel
                font.pixelSize: 15
                font.weight: Font.DemiBold
                elide: Text.ElideRight
            }
        }
    }

    // --- Switching the style ---

    // The round button at the top right corner, under the pointer
    Rectangle {
        id: switchButton

        readonly property bool shown: widget.hovered

        anchors.top: parent.top
        anchors.right: parent.right
        anchors.margins: 8
        width: 28
        height: 28
        radius: 14
        color: switchArea.containsMouse ? Theme.secondaryFillHover : Theme.secondaryFill
        opacity: shown ? 1 : 0
        scale: switchArea.pressed ? 0.88 : 1
        visible: opacity > 0
        Accessible.role: Accessible.Button
        Accessible.name: qsTr("Next clock style")
        Accessible.onPressAction: widget.next()

        Behavior on opacity { NumberAnimation { duration: 180; easing.type: Easing.OutCubic } }
        Behavior on scale { NumberAnimation { duration: 120; easing.type: Easing.OutCubic } }
        Behavior on color { ColorAnimation { duration: 120 } }

        Kirigami.Icon {
            anchors.centerIn: parent
            width: 14
            height: 14
            source: Qt.resolvedUrl("../../assets/icons/go-next-symbolic.svg")
            isMask: true
            color: Theme.label
        }

        MouseArea {
            id: switchArea

            anchors.fill: parent
            hoverEnabled: true
            onClicked: widget.next()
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
                color: modelData === widget.style ? Theme.label : Theme.tertiaryLabel

                Behavior on color { ColorAnimation { duration: 180 } }
            }
        }
    }

    // A style's content: shown while it is the chosen one; the new one settles in from a little
    // larger as the old one fades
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
}
