import QtQuick
import QtQuick.Layouts

import LumenFrontend
import Maia.SettingsKit
import Maia.Audio
import Maia.Apps

import "Texts.js" as Texts

// Maia Settings › Sound, in GNOME's manner: the output (its device, the card's configuration, its
// volume, over-amplification), the input (its device and volume), and the applications that play
// with a volume each. Everything comes from Maia.Audio (the audio service); a device plugged in
// never takes the sound away by itself, the user chooses it here.
SettingsPage {
    id: page

    title: qsTr("Sound")

    // The devices as choices ("Speaker – Raptor Lake-P/U/H cAVS"); the models' revision is the
    // dependency (a device plugged in, renamed)
    function choices(model) {
        const list = []
        for (let row = 0; model.revision >= 0 && row < model.count; ++row) {
            const d = model.get(row)
            list.push({ text: Texts.deviceName(d.name, d.origin), value: d.deviceId })
        }
        return list
    }

    // An application's icon: its desktop entry's, found by what the application tells of itself
    // (its id, its program, its name: "Google Chrome" is google-chrome.desktop), else the icon it
    // names; Apps.revision is the dependency (an application installed)
    function appIcon(appId, binary, appName, iconName) {
        const ids = [appId, binary, appName.toLowerCase().replace(/ /g, "-")]
            .filter(s => s.length > 0)
            .map(s => s.endsWith(".desktop") ? s : s + ".desktop")
        const id = Apps.revision >= 0 ? Apps.firstInstalled(ids) : ""
        const icon = id.length > 0 ? (Apps.app(id).icon || "") : ""
        const name = icon.length > 0 ? icon : iconName
        if (name.length === 0)
            return "application-x-executable"
        return name.startsWith("/") ? "file://" + name : name
    }

    // A device's "Configuration": the profiles of its card its port is in, offered only when there
    // are several (as GNOME; never "off" nor "pro-audio", the service leaves them out)
    function profileChoices(card, names) {
        return Audio.revision >= 0 && names.length > 1 ? Audio.profiles(card, names).map(p => ({ text: p.description, value: p.name })) : []
    }

    // --- The service is missing, or the sound server ---

    EmptyState {
        visible: !Audio.connected
        Layout.fillWidth: true
        iconName: "audio-volume-muted-symbolic"
        title: qsTr("Sound settings unavailable")
        description: qsTr("The audio service (maia-audio-service) is not running.")
    }

    InfoBar {
        visible: Audio.connected && !Audio.available
        Layout.fillWidth: true
        severity: "warning"
        title: qsTr("No sound server")
        message: qsTr("PipeWire (or PulseAudio) is not running in this session.")
    }

    // --- Output ---

    SettingsGroup {
        visible: Audio.available
        Layout.fillWidth: true
        title: qsTr("Output")

        SettingsCard {
            Layout.fillWidth: true
            iconName: Texts.iconFor(Audio.outputKind)
            title: qsTr("Output Device")

            ComboField {
                objectName: "outputField"
                implicitWidth: 340
                model: page.choices(Audio.outputs)
                value: Audio.defaultOutput
                onActivated: Audio.setDefault(currentValue)
            }
        }

        SettingsCard {
            id: outputConfiguration

            readonly property var choices: page.profileChoices(Audio.outputCard, Audio.outputProfiles)

            visible: choices.length > 1
            Layout.fillWidth: true
            iconName: "audio-card-symbolic"
            title: qsTr("Configuration")

            ComboField {
                objectName: "outputProfileField"
                implicitWidth: 340
                model: outputConfiguration.choices
                value: Audio.revision >= 0 ? Audio.activeProfile(Audio.outputCard) : ""
                onActivated: Audio.setProfile(Audio.outputCard, currentValue)
            }
        }

        SettingsCard {
            visible: Audio.defaultOutput.length > 0
            Layout.fillWidth: true
            title: qsTr("Output Volume")

            VolumeControl {
                objectName: "outputVolume"
                name: qsTr("Output Volume")
                volume: Audio.outputVolume
                muted: Audio.outputMuted
                maxVolume: Audio.maxVolume
                onMoved: volume => Audio.setOutputVolume(volume)
                onMuteToggled: Audio.setOutputMuted(!Audio.outputMuted)
            }
        }

        SettingsCard {
            Layout.fillWidth: true
            title: qsTr("Over-Amplification")
            description: qsTr("Allows the volume to go above 100 %, which can distort the sound")

            LSwitch {
                objectName: "overAmplificationSwitch"
                checked: Audio.overAmplification
                Accessible.name: qsTr("Over-Amplification")
                onToggled: Audio.overAmplification = checked
            }
        }
    }

    // --- Input ---

    SettingsGroup {
        visible: Audio.available && Audio.inputs.count > 0
        Layout.fillWidth: true
        title: qsTr("Input")

        SettingsCard {
            Layout.fillWidth: true
            iconName: "audio-input-microphone-symbolic"
            title: qsTr("Input Device")

            ComboField {
                objectName: "inputField"
                implicitWidth: 340
                model: page.choices(Audio.inputs)
                value: Audio.defaultInput
                onActivated: Audio.setDefault(currentValue)
            }
        }

        SettingsCard {
            id: inputConfiguration

            readonly property var choices: page.profileChoices(Audio.inputCard, Audio.inputProfiles)

            visible: choices.length > 1
            Layout.fillWidth: true
            iconName: "audio-card-symbolic"
            title: qsTr("Configuration")

            ComboField {
                objectName: "inputProfileField"
                implicitWidth: 340
                model: inputConfiguration.choices
                value: Audio.revision >= 0 ? Audio.activeProfile(Audio.inputCard) : ""
                onActivated: Audio.setProfile(Audio.inputCard, currentValue)
            }
        }

        SettingsCard {
            visible: Audio.defaultInput.length > 0
            Layout.fillWidth: true
            title: qsTr("Input Volume")

            VolumeControl {
                objectName: "inputVolume"
                name: qsTr("Input Volume")
                volume: Audio.inputVolume
                muted: Audio.inputMuted
                maxVolume: Audio.maxVolume
                onMoved: volume => Audio.setInputVolume(volume)
                onMuteToggled: Audio.setInputMuted(!Audio.inputMuted)
            }
        }
    }

    // --- The applications that play (GNOME's Volume Levels) ---

    SettingsGroup {
        visible: Audio.available
        Layout.fillWidth: true
        title: qsTr("Applications")

        LText {
            visible: Audio.streams.count === 0
            Layout.fillWidth: true
            text: qsTr("No application is playing sound.")
            color: Theme.textSecondary
            wrapMode: Text.Wrap
        }

        Repeater {
            model: Audio.streams

            delegate: SettingsCard {
                id: streamCard

                required property var model

                objectName: "stream:" + model.streamId
                Layout.fillWidth: true
                appIcon: true
                iconName: page.appIcon(model.appId, model.binary, model.appName, model.iconName)
                title: model.appName
                description: model.title !== model.appName ? model.title : ""

                VolumeControl {
                    name: streamCard.model.appName
                    volume: streamCard.model.volume
                    muted: streamCard.model.muted
                    maxVolume: Audio.maxVolume
                    onMoved: volume => Audio.setStreamVolume(streamCard.model.streamId, volume)
                    onMuteToggled: Audio.setStreamMuted(streamCard.model.streamId, !streamCard.model.muted)
                }
            }
        }
    }
}
