import QtQuick
import QtQuick.Layouts

import LumenFrontend
import Maia.SettingsKit

import "Texts.js" as Texts

// A volume: the mute button (its icon tells the level), the slider and the percentage. The values
// come from the caller; it tells what the user did.
RowLayout {
    id: control

    property real volume: 0
    property bool muted: false
    property real maxVolume: 1
    property string name

    signal moved(real volume)
    signal muteToggled()

    spacing: Theme.spacingS

    IconButton {
        objectName: "muteButton"
        iconName: Texts.volumeIcon(control.volume, control.muted)
        tip: control.muted ? qsTr("Unmute") : qsTr("Mute")
        onClicked: control.muteToggled()
    }

    LSlider {
        objectName: "volumeSlider"
        Layout.preferredWidth: 220
        from: 0
        to: control.maxVolume
        // 5 % a notch of the wheel, as the volume keys (also with over-amplification's 150 %)
        stepSize: 0.05
        value: control.volume
        opacity: control.muted ? 0.5 : 1
        Accessible.name: control.name
        onMoved: control.moved(value)
    }

    LText {
        Layout.preferredWidth: 44
        horizontalAlignment: Text.AlignRight
        text: Texts.percent(control.volume)
        color: control.muted ? Theme.textSecondary : Theme.textPrimary
        font.features: { "tnum": 1 }
    }
}
