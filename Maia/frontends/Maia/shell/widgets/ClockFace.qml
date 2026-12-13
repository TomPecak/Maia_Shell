import QtQuick

import MaiaFrontend

// An analog clock face as iPadOS's Clock widget draws it: the twelve numerals, the hour and the
// minute hands, the orange second hand that ticks. Items, not a canvas: a tick only turns the
// hands (no repaint).
Item {
    id: face

    property date time: new Date()
    property bool seconds: true
    // A word under the middle (the day: "SAT"); "" none
    property string caption: ""

    readonly property real radius: Math.min(width, height) / 2
    readonly property real hours: time.getHours() % 12 + time.getMinutes() / 60
    readonly property real minutes: time.getMinutes() + (seconds ? time.getSeconds() / 60 : 0)

    // The dial: a fill a little darker than the card
    Rectangle {
        anchors.centerIn: parent
        width: face.radius * 2
        height: width
        radius: width / 2
        color: Theme.fill
    }

    Repeater {
        model: 12

        delegate: Text {
            required property int index

            readonly property real angle: (index + 1) * Math.PI / 6
            readonly property real distance: face.radius * 0.78

            x: face.width / 2 + Math.sin(angle) * distance - width / 2
            y: face.height / 2 - Math.cos(angle) * distance - height / 2
            text: index + 1
            color: Theme.label
            font.pixelSize: Math.round(face.radius * 0.17)
            font.weight: Font.DemiBold
            font.features: ({ "tnum": 1 })
        }
    }

    Text {
        anchors.horizontalCenter: parent.horizontalCenter
        y: face.height / 2 + face.radius * 0.28
        visible: face.caption.length > 0
        text: face.caption
        color: Theme.secondaryLabel
        font.pixelSize: Math.round(face.radius * 0.13)
        font.weight: Font.DemiBold
        font.letterSpacing: 0.5
    }

    Hand { length: face.radius * 0.5; thickness: face.radius * 0.075; angle: face.hours * 30; color: Theme.label }
    Hand { length: face.radius * 0.74; thickness: face.radius * 0.055; angle: face.minutes * 6; color: Theme.label }

    // The second hand with its tail; it ticks with a short overshoot as a quartz movement does
    Rectangle {
        id: secondHand

        visible: face.seconds
        x: face.width / 2 - width / 2
        y: face.height / 2 - face.radius * 0.84
        width: Math.max(1.5, face.radius * 0.022)
        height: face.radius * (0.84 + 0.18)
        radius: width / 2
        color: Theme.orange
        antialiasing: true
        transform: Rotation {
            origin.x: secondHand.width / 2
            origin.y: face.radius * 0.84
            angle: face.time.getSeconds() * 6

            Behavior on angle {
                RotationAnimation { duration: 180; direction: RotationAnimation.Clockwise; easing.type: Easing.OutBack; easing.overshoot: 1.6 }
            }
        }
    }

    // The middle: the second hand's orange dot (the hands' when there are no seconds)
    Rectangle {
        anchors.centerIn: parent
        width: face.radius * 0.12
        height: width
        radius: width / 2
        color: face.seconds ? Theme.orange : Theme.label

        Rectangle {
            anchors.centerIn: parent
            width: parent.width * 0.4
            height: width
            radius: width / 2
            color: Theme.card
        }
    }

    // A hand from the middle, rounded, turned by `angle` (degrees, 0 at twelve)
    component Hand: Rectangle {
        id: hand

        property real length
        property real thickness
        property real angle

        x: face.width / 2 - width / 2
        y: face.height / 2 - length + width / 2
        width: thickness
        height: length
        radius: width / 2
        antialiasing: true
        transform: Rotation {
            origin.x: hand.width / 2
            origin.y: hand.length - hand.width / 2
            angle: hand.angle
        }
    }
}
