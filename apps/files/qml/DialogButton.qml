import QtQuick
import QtQuick.Templates as T

import LumenFrontend

// A button of a dialog: the accent one for the suggested answer, the standard one for the others
T.Button {
    id: control

    property bool accent: false

    hoverEnabled: true
    focusPolicy: Qt.StrongFocus
    leftPadding: Theme.spacingL
    rightPadding: Theme.spacingL
    implicitWidth: Math.max(96, implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: 32

    Keys.onReturnPressed: clicked()
    Keys.onEnterPressed: clicked()

    contentItem: LText {
        text: control.text
        color: control.accent ? Theme.onAccent : Theme.textPrimary
        font.weight: control.accent ? Font.DemiBold : Font.Normal
        horizontalAlignment: Text.AlignHCenter
        opacity: control.enabled ? 1 : 0.5
    }

    background: Rectangle {
        radius: Theme.radiusSmall
        color: control.accent ? (control.pressed ? Theme.accentPressed : control.hovered ? Theme.accentHover : Theme.accent)
                              : (control.pressed ? Theme.subtlePressed : control.hovered ? Theme.controlStrong : Theme.control)
        border.width: control.visualFocus ? 2 : (control.accent ? 0 : 1)
        border.color: control.visualFocus ? Theme.textPrimary : Theme.stroke

        Behavior on color { ColorAnimation { duration: Theme.durationFast } }
    }
}
