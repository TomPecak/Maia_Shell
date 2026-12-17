import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T

import LumenFrontend
import Maia.SettingsKit
import Maia.Displays

import "Texts.js" as Texts

// Settings › Displays, laid out like GNOME's Displays panel: with more than one screen their
// arrangement on top (drag them to match the desk) and the primary display; then the chosen
// screen's orientation, resolution, refresh rate and scale. Nothing changes until Apply; then the
// screens change and a question asks to keep them, reverting by itself after 20 seconds (a black
// screen or a mode the monitor cannot show cannot lock anybody out).
//
// The layout and its arithmetic (snapping, scales, the countdown) are DisplayLayout's (C++); this
// page only draws them.
SettingsPage {
    id: page

    title: qsTr("Displays")

    // The screen whose settings are shown below the arrangement
    property int selected: Math.max(0, layout.primaryRow)
    readonly property bool several: layout.count > 1

    DisplayLayout {
        id: layout

        objectName: "displayLayout"
    }

    // A role of a row of the layout
    function at(row, role) {
        return layout.revision >= 0 ? layout.data(layout.index(row, 0), role) : undefined
    }

    function nameOf(row) {
        return Texts.displayName(at(row, DisplayLayout.BuiltInRole), at(row, DisplayLayout.MakeRole) || "", at(row, DisplayLayout.ModelRole) || "",
                                 at(row, DisplayLayout.DiagonalRole) || 0, at(row, DisplayLayout.NameRole) || "")
    }

    // --- The service is missing, or KDE arranges the screens ---

    EmptyState {
        visible: !Displays.connected
        Layout.fillWidth: true
        iconName: "preferences-desktop-display-randr-symbolic"
        title: qsTr("Display settings unavailable")
        description: qsTr("The displays service (maia-displays-service) is not running.")
    }

    InfoBar {
        visible: Displays.connected && !Displays.canConfigure
        Layout.fillWidth: true
        severity: "info"
        title: qsTr("The displays cannot be changed in this session")
        message: qsTr("The compositor does not let other programs arrange its displays.")
    }

    InfoBar {
        visible: layout.error.length > 0
        Layout.fillWidth: true
        severity: "error"
        title: qsTr("The displays could not be changed")
        message: layout.error
    }

    // --- Arrangement: the screens as rectangles, dragged into place ---

    SettingsGroup {
        visible: Displays.canConfigure && page.several
        Layout.fillWidth: true
        title: qsTr("Arrangement")

        Rectangle {
            id: arrangement

            // Logical pixels to the drawing, with room around
            readonly property real fit: layout.bounds.width > 0
                                        ? Math.min((width - 80) / layout.bounds.width, (height - 60) / layout.bounds.height) : 1
            readonly property real offsetX: (width - layout.bounds.width * fit) / 2
            readonly property real offsetY: (height - layout.bounds.height * fit) / 2

            Layout.fillWidth: true
            Layout.preferredHeight: 240
            radius: Theme.radiusMedium
            color: Theme.control
            border.width: 1
            border.color: Theme.stroke

            Repeater {
                model: layout

                delegate: Rectangle {
                    id: tile

                    required property int index
                    readonly property bool chosen: page.selected === index
                    // The row's values (DisplayLayout.data, through page.at)
                    readonly property bool on: page.at(index, DisplayLayout.EnabledRole) === true
                    readonly property bool primary: page.at(index, DisplayLayout.PrimaryRole) === true

                    // Where the layout puts it; while dragged, where the pointer takes it (a
                    // translation, the binding stays); dropped, it glides from there to its place
                    property point slide: Qt.point(0, 0)
                    property point dragged: Qt.point(0, 0)

                    x: arrangement.offsetX + (page.at(index, DisplayLayout.XRole) || 0) * arrangement.fit
                    y: arrangement.offsetY + (page.at(index, DisplayLayout.YRole) || 0) * arrangement.fit
                    width: (page.at(index, DisplayLayout.LogicalWidthRole) || 0) * arrangement.fit
                    height: (page.at(index, DisplayLayout.LogicalHeightRole) || 0) * arrangement.fit
                    visible: on
                    objectName: "tile" + index
                    radius: Theme.radiusSmall
                    color: chosen ? Theme.accent : Theme.controlStrong
                    border.width: 1
                    border.color: chosen ? Theme.accentPressed : Theme.stroke
                    z: drag.active ? 2 : (chosen ? 1 : 0)
                    transform: Translate {
                        x: tile.slide.x + (drag.active ? drag.activeTranslation.x : 0)
                        y: tile.slide.y + (drag.active ? drag.activeTranslation.y : 0)
                    }

                    Behavior on color { ColorAnimation { duration: 150 } }

                    NumberAnimation on slide.x { id: slideX; running: false; to: 0; duration: 220; easing.type: Easing.OutCubic }
                    NumberAnimation on slide.y { id: slideY; running: false; to: 0; duration: 220; easing.type: Easing.OutCubic }

                    // The number of the screen, as GNOME shows it, and its name
                    Column {
                        anchors.centerIn: parent
                        width: parent.width - 12
                        spacing: 2

                        Rectangle {
                            anchors.horizontalCenter: parent.horizontalCenter
                            width: 22
                            height: 22
                            radius: 11
                            color: tile.chosen ? Theme.onAccent : Theme.accent

                            LText {
                                anchors.centerIn: parent
                                text: tile.index + 1
                                font.pixelSize: Theme.fontCaption
                                font.weight: Font.DemiBold
                                color: tile.chosen ? Theme.accent : Theme.onAccent
                            }
                        }
                        LText {
                            width: parent.width
                            horizontalAlignment: Text.AlignHCenter
                            text: page.nameOf(tile.index)
                            font.pixelSize: Theme.fontCaption
                            color: tile.chosen ? Theme.onAccent : Theme.textPrimary
                            elide: Text.ElideRight
                        }
                        LText {
                            width: parent.width
                            horizontalAlignment: Text.AlignHCenter
                            visible: tile.primary
                            text: qsTr("Primary")
                            font.pixelSize: 10
                            color: tile.chosen ? Theme.onAccent : Theme.textSecondary
                        }
                    }

                    TapHandler {
                        onTapped: page.selected = tile.index
                    }

                    // Dropped: the layout snaps it to the others, the tile glides there
                    DragHandler {
                        id: drag

                        target: null
                        enabled: !layout.busy && !layout.confirming
                        onActiveTranslationChanged: {
                            if (active)
                                tile.dragged = activeTranslation
                        }
                        onActiveChanged: {
                            page.selected = tile.index
                            if (active)
                                return
                            // Where it was let go, on the drawing
                            const dropX = tile.x + tile.dragged.x
                            const dropY = tile.y + tile.dragged.y
                            layout.moveTo(tile.index,
                                          Math.round((dropX - arrangement.offsetX) / arrangement.fit + layout.bounds.x),
                                          Math.round((dropY - arrangement.offsetY) / arrangement.fit + layout.bounds.y))
                            tile.slide = Qt.point(dropX - tile.x, dropY - tile.y)
                            tile.dragged = Qt.point(0, 0)
                            slideX.restart()
                            slideY.restart()
                        }
                    }
                }
            }
        }

        LText {
            Layout.fillWidth: true
            text: qsTr("Drag the displays to match how they stand on your desk.")
            font.pixelSize: Theme.fontCaption
            color: Theme.textSecondary
            wrapMode: Text.Wrap
        }

        SettingsCard {
            Layout.fillWidth: true
            iconName: "preferences-desktop-display-randr-symbolic"
            title: qsTr("Primary display")
            description: qsTr("The dock, the panels and the control center are shown there")

            ComboField {
                objectName: "primaryField"
                implicitWidth: 340
                model: {
                    const list = []
                    for (let i = 0; i < layout.count; ++i) {
                        if (page.at(i, DisplayLayout.EnabledRole))
                            list.push({ text: page.nameOf(i), value: i })
                    }
                    return list
                }
                value: layout.primaryRow
                enabled: !layout.busy && !layout.confirming
                onActivated: layout.setPrimary(currentValue)
            }
        }
    }

    // --- Every screen, those that are off too (the drawing has only those that are on): the way
    // back to a screen turned off, as in GNOME ---

    SettingsGroup {
        visible: Displays.canConfigure && page.several
        Layout.fillWidth: true
        title: qsTr("Displays")

        Repeater {
            model: layout.count

            delegate: SettingsCard {
                id: row

                required property int index
                readonly property bool on: page.at(index, DisplayLayout.EnabledRole) === true
                readonly property bool chosen: page.selected === index

                objectName: "display" + index
                Layout.fillWidth: true
                clickable: true
                chevron: false
                iconName: "preferences-desktop-display-randr-symbolic"
                title: (index + 1) + "  " + page.nameOf(index)
                description: Texts.status(on, page.at(index, DisplayLayout.PrimaryRole) === true,
                                          page.at(index, DisplayLayout.WidthRole) || 0, page.at(index, DisplayLayout.HeightRole) || 0,
                                          page.at(index, DisplayLayout.RefreshRole) || 0)
                Accessible.name: page.nameOf(index)
                onClicked: page.selected = index

                LIcon {
                    iconName: "checkmark-symbolic"
                    size: 16
                    tint: Theme.accent
                    opacity: row.chosen ? 1 : 0
                }
            }
        }
    }

    // --- The chosen screen ---

    SettingsGroup {
        visible: Displays.canConfigure && layout.count > 0
        Layout.fillWidth: true
        objectName: "selectedGroup"
        title: layout.count > 0 ? page.nameOf(page.selected) : ""

        SettingsCard {
            visible: page.several
            Layout.fillWidth: true
            iconName: "preferences-desktop-display-randr-symbolic"
            title: qsTr("Use this display")

            LSwitch {
                objectName: "enabledSwitch"
                checked: page.at(page.selected, DisplayLayout.EnabledRole) === true
                enabled: !layout.busy && !layout.confirming
                Accessible.name: qsTr("Use this display")
                onToggled: layout.setEnabled(page.selected, checked)
            }
        }

        SettingsCard {
            readonly property bool on: page.at(page.selected, DisplayLayout.EnabledRole) === true

            visible: on
            Layout.fillWidth: true
            iconName: "object-rotate-right-symbolic"
            title: qsTr("Orientation")

            ComboField {
                implicitWidth: 340
                model: Texts.orientations()
                value: page.at(page.selected, DisplayLayout.TransformRole)
                enabled: !layout.busy && !layout.confirming
                onActivated: layout.setTransform(page.selected, currentValue)
            }
        }

        SettingsCard {
            visible: page.at(page.selected, DisplayLayout.EnabledRole) === true
            Layout.fillWidth: true
            iconName: "preferences-desktop-display-randr-symbolic"
            title: qsTr("Resolution")

            ComboField {
                implicitWidth: 340
                model: (page.at(page.selected, DisplayLayout.SizesRole) || []).map(s => ({
                    text: Texts.resolution(s.width, s.height) + (s.preferred ? " " + qsTr("(recommended)") : ""),
                    value: s.width + "x" + s.height
                }))
                value: page.at(page.selected, DisplayLayout.WidthRole) + "x" + page.at(page.selected, DisplayLayout.HeightRole)
                enabled: !layout.busy && !layout.confirming
                onActivated: {
                    const [w, h] = currentValue.split("x").map(Number)
                    layout.setSize(page.selected, w, h)
                }
            }
        }

        SettingsCard {
            visible: page.at(page.selected, DisplayLayout.EnabledRole) === true
                     && (page.at(page.selected, DisplayLayout.RefreshRatesRole) || []).length > 1
            Layout.fillWidth: true
            iconName: "chronometer-symbolic"
            title: qsTr("Refresh rate")

            ComboField {
                implicitWidth: 340
                model: (page.at(page.selected, DisplayLayout.RefreshRatesRole) || []).map(r => ({ text: Texts.refresh(r), value: r }))
                value: page.at(page.selected, DisplayLayout.RefreshRole)
                enabled: !layout.busy && !layout.confirming
                onActivated: layout.setRefresh(page.selected, currentValue)
            }
        }

        SettingsCard {
            id: scaleCard

            readonly property var scales: page.at(page.selected, DisplayLayout.ScalesRole) || []

            visible: page.at(page.selected, DisplayLayout.EnabledRole) === true
            Layout.fillWidth: true
            iconName: "zoom-in-symbolic"
            title: qsTr("Scale")
            description: qsTr("Makes text and everything else larger")

            // GNOME's row of scale buttons: every choice in sight, one click. Below the title, the
            // whole width: a 4K screen offers nine of them
            below: Flow {
                Layout.fillWidth: true
                Layout.bottomMargin: Theme.spacingXS
                spacing: Theme.spacingXS

                // A count, not the list: every change gives a new list, and the buttons are made
                // again only when there are more or fewer of them
                Repeater {
                    model: scaleCard.scales.length

                    delegate: T.AbstractButton {
                        id: scaleButton

                        required property int index
                        readonly property real value: scaleCard.scales[index] ?? 1
                        readonly property bool chosen: Math.abs(page.at(page.selected, DisplayLayout.ScaleRole) - value) < 0.001

                        objectName: "scale" + Math.round(value * 100)
                        implicitWidth: 64
                        implicitHeight: 32
                        enabled: !layout.busy && !layout.confirming
                        hoverEnabled: true
                        Accessible.name: Texts.scale(value)
                        onClicked: layout.setScale(page.selected, value)

                        background: Rectangle {
                            radius: Theme.radiusSmall
                            color: scaleButton.chosen ? Theme.accent
                                 : scaleButton.hovered ? Theme.controlStrong : Theme.control
                            border.width: 1
                            border.color: scaleButton.chosen ? Theme.accent : Theme.stroke

                            Behavior on color { ColorAnimation { duration: 120 } }
                        }
                        contentItem: LText {
                            text: Texts.scale(scaleButton.value)
                            horizontalAlignment: Text.AlignHCenter
                            verticalAlignment: Text.AlignVCenter
                            font.pixelSize: Theme.fontCaption
                            color: scaleButton.chosen ? Theme.onAccent : Theme.textPrimary
                        }
                    }
                }
            }
        }
    }

    // --- Apply: only when something changed ---

    RowLayout {
        objectName: "applyRow"
        visible: Displays.canConfigure && layout.dirty
        Layout.fillWidth: true
        spacing: Theme.spacingS

        Item { Layout.fillWidth: true }

        StandardButton {
            objectName: "resetButton"
            text: qsTr("Reset")
            enabled: !layout.busy
            onClicked: layout.reset()
        }
        AccentButton {
            objectName: "applyButton"
            text: qsTr("Apply")
            enabled: !layout.busy && !layout.confirming
            opacity: enabled ? 1 : 0.45
            Layout.preferredWidth: Math.max(implicitWidth, 120)
            onClicked: layout.apply()
        }
    }

    // --- Keep the new settings? ---

    ContentDialog {
        id: keepDialog

        objectName: "keepDialog"
        title: qsTr("Keep these display settings?")
        primaryText: qsTr("Keep Changes")
        secondaryText: qsTr("Revert")
        onAccepted: layout.keep()
        onRejected: layout.restore()
        // Escape as well (as GNOME does): nothing is kept without a yes
        onClosed: {
            if (layout.confirming)
                layout.restore()
        }

        LText {
            Layout.fillWidth: true
            text: qsTr("The settings will be reverted in %n second(s).", "", layout.secondsLeft)
            wrapMode: Text.Wrap
        }
    }

    Connections {
        target: layout

        function onConfirmingChanged() {
            if (layout.confirming)
                keepDialog.open()
            else
                keepDialog.close()
        }
    }

    // --- Testing: maia-settings --page displays --action end (scrolled to the end), --action
    // builtin (the built-in display chosen), --action confirm (its scale changed and applied),
    // --action off (the built-in display turned off, not applied) ---

    Timer {
        running: SettingsApp.testAction.length > 0 && layout.count > 0
        interval: 800
        onTriggered: {
            const action = SettingsApp.testAction
            SettingsApp.testAction = ""
            const builtIn = [...Array(layout.count).keys()].find(row => page.at(row, DisplayLayout.BuiltInRole) === true)
            if (action === "end") {
                page.contentItem.contentY = Math.max(0, page.contentItem.contentHeight - page.height)
            } else if (action === "builtin" && builtIn !== undefined) {
                page.selected = builtIn
                page.contentItem.contentY = Math.max(0, page.contentItem.contentHeight - page.height)
            } else if (action === "off" && builtIn !== undefined) {
                layout.setEnabled(builtIn, false)
                page.selected = builtIn
            } else if (action === "confirm" && builtIn !== undefined) {
                layout.setScale(builtIn, 1.25)
                layout.apply()
            }
        }
    }
}
