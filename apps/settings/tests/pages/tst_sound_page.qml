import QtQuick
import QtTest

import Maia.Audio

// The Sound page against the real audio service on its fake sound server (with-audio-service.sh:
// the laptop's speakers at 70 %, the monitor's HDMI sound, a microphone, Firefox playing). What a
// user does: the output device and its configuration shown, the volume set by a click on its
// slider, muted by its button, the monitor chosen as the output, over-amplification turned on
// (the slider goes to 150 %), an application muted.
Item {
    id: root

    width: 1000
    height: 900

    Component {
        id: pageComponent

        // The page's own file, as Maia Settings loads it
        Loader {
            width: root.width
            height: root.height
            source: Qt.resolvedUrl("../../pages/sound/SoundPage.qml")
        }
    }

    // Items and popups: a popup is in its parent's data, its items under its contentItem
    function findAll(object, predicate, out) {
        out = out || []
        if (!object)
            return out
        if (predicate(object))
            out.push(object)
        const children = Array.isArray(object.data) || (object.data && typeof object.data === "object") ? object.data : (object.children || [])
        for (let i = 0; i < children.length; ++i)
            findAll(children[i], predicate, out)
        if (object.contentItem && object.contentItem !== object && Array.prototype.indexOf.call(children, object.contentItem) < 0)
            findAll(object.contentItem, predicate, out)
        return out
    }

    function find(object, name) {
        return findAll(object, o => o.objectName === name)[0]
    }

    TestCase {
        name: "SoundPage"
        when: windowShown

        readonly property string speaker: "alsa_output.pci-0000_00_1f.3.HiFi__Speaker__sink"
        readonly property string hdmi: "alsa_output.pci-0000_00_1f.3.HiFi__HDMI1__sink"

        function _open() {
            const page = createTemporaryObject(pageComponent, root)
            tryVerify(() => Audio.available && Audio.outputs.count === 2, 5000)
            tryVerify(() => find(page.item, "outputVolume") !== undefined, 5000)
            return page.item
        }

        // Scrolled into sight first, as a user would (the page may be taller than the window)
        function _click(page, item, x, y) {
            waitForRendering(page)
            const flick = page.contentItem
            const top = item.mapToItem(flick.contentItem, 0, 0).y
            if (top < flick.contentY || top + item.height > flick.contentY + flick.height)
                flick.contentY = Math.max(0, Math.min(top - 40, flick.contentHeight - flick.height))
            waitForRendering(page)
            if (x === undefined)
                mouseClick(item)
            else
                mouseClick(item, x, y)
        }

        function test_1_what_is_shown() {
            const page = _open()
            const output = find(page, "outputField")
            compare(output.value, speaker)
            // The monitor named by what is plugged in; the headphones' port not (nothing in the jack)
            compare(output.count, 2)
            compare(output.displayText, "Speaker – Raptor Lake-P/U/H cAVS")
            compare(output.textOf(Audio.outputs.get(1)), "HDMI / DisplayPort 1 Output – DELL U2725QE")
            // As GNOME: no "Configuration" for the speakers (in one profile only), one for the
            // microphone (in two), never "off" nor "pro-audio"
            verify(!find(page, "outputProfileField").parent.visible)
            const inputProfiles = find(page, "inputProfileField")
            verify(inputProfiles.parent.visible)
            compare(inputProfiles.count, 2)
            compare(inputProfiles.valueAt(1), "HiFi (HDMI1, Headphones, Mic1)")
            compare(inputProfiles.currentValue, "HiFi (HDMI1, Mic1, Speaker)")
            compare(inputProfiles.displayText, "HiFi (HDMI1, Mic1, Speaker)")
            compare(find(page, "inputField").count, 1)
            const volume = find(page, "outputVolume")
            fuzzyCompare(volume.volume, 0.7, 0.01)
            verify(!volume.muted)
            // Firefox plays
            verify(find(page, "stream:30") !== undefined)
            compare(find(page, "stream:30").title, "Firefox")
        }

        function test_2_the_volume_and_mute() {
            const page = _open()
            const slider = find(find(page, "outputVolume"), "volumeSlider")
            // A click at 40 % of the track
            _click(page, slider, slider.leftPadding + slider.availableWidth * 0.4, slider.height / 2)
            tryVerify(() => Math.abs(Audio.outputVolume - 0.4) < 0.03, 5000)
            // The mouse wheel: 5 % a notch, up and down
            const before = Audio.outputVolume
            mouseWheel(slider, slider.width / 2, slider.height / 2, 0, 120)
            tryVerify(() => Math.abs(Audio.outputVolume - (before + 0.05)) < 0.005, 5000)
            mouseWheel(slider, slider.width / 2, slider.height / 2, 0, -240)
            tryVerify(() => Math.abs(Audio.outputVolume - (before - 0.05)) < 0.005, 5000)
            _click(page, find(find(page, "outputVolume"), "muteButton"))
            tryVerify(() => Audio.outputMuted, 5000)
            _click(page, find(find(page, "outputVolume"), "muteButton"))
            tryVerify(() => !Audio.outputMuted, 5000)
        }

        function test_3_the_monitor_as_the_output() {
            const page = _open()
            const output = find(page, "outputField")
            // Chosen in the list (as the box does on a click: its index, then activated)
            const index = output.indexOfValue(hdmi)
            output.currentIndex = index
            output.activated(index)
            tryCompare(Audio, "defaultOutput", hdmi, 5000)
            tryCompare(output, "value", hdmi, 5000)
            compare(output.currentIndex, output.indexOfValue(hdmi))
            compare(output.displayText, "HDMI / DisplayPort 1 Output – DELL U2725QE")
            // Back
            const back = output.indexOfValue(speaker)
            output.currentIndex = back
            output.activated(back)
            tryCompare(Audio, "defaultOutput", speaker, 5000)
        }

        function test_4_over_amplification() {
            const page = _open()
            const slider = find(find(page, "outputVolume"), "volumeSlider")
            compare(slider.to, 1)
            _click(page, find(page, "overAmplificationSwitch"))
            tryCompare(Audio, "overAmplification", true, 5000)
            tryCompare(slider, "to", 1.5, 5000)
            _click(page, find(page, "overAmplificationSwitch"))
            tryCompare(Audio, "overAmplification", false, 5000)
            tryCompare(slider, "to", 1, 5000)
        }

        function test_5_an_application_muted() {
            const page = _open()
            const firefox = find(page, "stream:30")
            _click(page, find(firefox, "muteButton"))
            tryVerify(() => findAll(find(page, "stream:30"), o => o.objectName === "muteButton")[0].iconName === "audio-volume-muted-symbolic", 5000)
        }
    }
}
