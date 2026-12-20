import QtQuick
import QtQuick.Templates as T

import LumenFrontend

// Fluent style slider: thin track filled with the accent color, round thumb with an accent
// dot which grows on hover and shrinks while dragged.
//
// The mouse wheel over it moves it a step per notch (a touchpad's scroll, parts of a step) and
// tells moved(), as dragging does; at either end the wheel goes on to the page around it. The
// step: stepSize, 5 % of the range unless the caller sets one (the arrow keys use it too).
T.Slider {
    id: control

    hoverEnabled: true
    wheelEnabled: true
    stepSize: (to - from) / 20
    implicitWidth: 200
    implicitHeight: 32

    background: Item {
        x: control.leftPadding
        y: control.topPadding + control.availableHeight / 2 - height / 2
        width: control.availableWidth
        height: 4

        Rectangle {
            anchors.fill: parent
            radius: 2
            color: Theme.controlStrong
        }

        Rectangle {
            width: control.visualPosition * parent.width
            height: parent.height
            radius: 2
            color: Theme.accent

            Behavior on color { ColorAnimation { duration: Theme.durationNormal } }
        }
    }

    handle: Rectangle {
        x: control.leftPadding + control.visualPosition * (control.availableWidth - width)
        y: control.topPadding + control.availableHeight / 2 - height / 2
        width: 20
        height: 20
        radius: 10
        color: Theme.dark ? "#454545" : "#FFFFFF"
        border.width: 1
        border.color: Theme.stroke

        Rectangle {
            anchors.centerIn: parent
            width: control.pressed ? 10 : control.hovered ? 14 : 12
            height: width
            radius: width / 2
            color: Theme.accent

            Behavior on width { NumberAnimation { duration: Theme.durationFast; easing.type: Theme.easingEnter } }
        }
    }
}
