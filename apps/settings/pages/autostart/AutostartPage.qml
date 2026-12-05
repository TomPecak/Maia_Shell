import QtQuick
import QtQuick.Layouts

import LumenFrontend
import Maia.SettingsKit
import Maia.Autostart

// Settings › Startup Apps, laid out like Windows 11's Apps › Startup and GNOME Tweaks' Startup
// Applications: the apps that start when you sign in, each with its switch, and "Add app" by the
// list it adds to. Below, folded, the background services (daemons and helpers of the system and
// of other programs; Maia.Autostart tells which is which): the list a user looks at stays theirs,
// and the rest is one click away with what turning one off means. The choices are the XDG autostart entries in ~/.config/autostart, so KDE and
// GNOME read the same ones; they apply from the next sign-in, which the page says once, above the
// list (where the eye starts), not on every row.
//
// A whole card toggles its switch (as the Notifications page): a large target, the switch shows
// the state, at once (Maia.Autostart shows it before the service answers). An entry of the
// user's own can be removed: the row goes at once and the file only when the "Undo" message is
// gone (as Wi-Fi's Forget), so a slip is one click to undo and nothing asks "Are you sure?". An
// entry of the system can only be turned off: removing it would come back with the next update.
SettingsPage {
    id: page

    title: qsTr("Startup Apps")

    // Entries removed but not deleted yet (their undo message is still shown)
    property var pending: []
    // The background services unfolded
    property bool servicesShown: false

    function remove(id, name) {
        pending = pending.concat([id])
        const removed = pending.slice()
        SettingsApp.toast(removed.length === 1 ? qsTr("“%1” removed from startup").arg(name)
                                               : qsTr("%1 apps removed from startup").arg(removed.length),
                          qsTr("Undo"),
                          () => { page.pending = [] },
                          () => {
                              for (const entry of removed) {
                                  Autostart.remove(entry, error => {
                                      if (error.length > 0)
                                          SettingsApp.toast(error)
                                  })
                              }
                              page.pending = page.pending.filter(entry => removed.indexOf(entry) < 0)
                          })
    }

    function setEnabled(id, enabled) {
        Autostart.setEnabled(id, enabled, error => {
            if (error.length > 0)
                SettingsApp.toast(error)
        })
    }

    // An icon name of the theme, or a file of the entry's own (Icon=/opt/app/icon.png)
    function iconOf(icon) {
        if (icon.length === 0)
            return "application-x-executable"
        return icon.startsWith("/") ? "file://" + icon : icon
    }

    AutostartModel {
        id: apps

        kind: AutostartModel.Applications
    }

    AutostartModel {
        id: services

        kind: AutostartModel.BackgroundServices
    }

    AddAppDialog { id: addDialog }

    EmptyState {
        visible: !Autostart.connected
        iconName: "system-run-symbolic"
        title: qsTr("Startup apps unavailable")
        description: qsTr("The session service (maia-session-service) is not running.")
    }

    InfoBar {
        visible: Autostart.connected
        severity: "info"
        message: qsTr("Changes apply the next time you sign in.")
    }

    SettingsGroup {
        visible: Autostart.connected
        title: qsTr("Apps that start when you sign in")

        headerExtra: StandardButton {
            objectName: "addAppButton"
            iconName: "list-add-symbolic"
            text: qsTr("Add app")
            onClicked: addDialog.ask()
        }

        SettingsCard {
            visible: apps.count === page.pending.filter(id => apps.indexOf(id) >= 0).length
            iconName: "system-run-symbolic"
            title: qsTr("No startup apps")
            description: qsTr("Apps you add here start when you sign in.")
        }

        Repeater {
            model: apps

            EntryCard {}
        }
    }

    // The daemons and helpers of the system and of other programs: folded, so the list above stays
    // the user's own apps; one click away for who looks for them, with what turning one off means
    SettingsGroup {
        visible: Autostart.connected && services.count > 0

        SettingsCard {
            id: servicesHeader

            objectName: "servicesHeader"
            iconName: "system-run-symbolic"
            title: qsTr("Background services")
            description: qsTr("Parts of the system and of other programs that run without a window. Turning one off can stop a feature from working.")
            clickable: true
            chevron: false
            onClicked: page.servicesShown = !page.servicesShown
            Accessible.role: Accessible.Button
            Accessible.name: title
            Accessible.description: page.servicesShown ? qsTr("Expanded") : qsTr("Collapsed")

            LText {
                text: services.count
                color: Theme.textSecondary
            }

            LIcon {
                iconName: "go-down-symbolic"
                size: 16
                tint: Theme.textSecondary
                rotation: page.servicesShown ? 180 : 0

                Behavior on rotation { NumberAnimation { duration: Theme.durationFast; easing.type: Easing.OutCubic } }
            }
        }

        Repeater {
            model: services

            EntryCard {
                visible: page.servicesShown && !removed
            }
        }
    }

    // One entry: its icon, name and what it does, its switch; the user's own can be removed
    component EntryCard: SettingsCard {
        id: entryCard

        // The roles through model.*: "enabled" would shadow the card's own property
        required property var model
        readonly property string entryId: model.id
        readonly property bool starts: model.enabled
        readonly property bool changeable: model.changeable
        readonly property bool removable: model.removable
        readonly property bool removed: page.pending.indexOf(entryId) >= 0

        objectName: "entry:" + entryId
        visible: !removed
        appIcon: true
        iconName: page.iconOf(model.icon)
        title: model.name.length > 0 ? model.name : entryId
        description: model.comment.length > 0 ? model.comment : model.command
        clickable: changeable
        chevron: false
        onClicked: page.setEnabled(entryId, !starts)

        IconButton {
            visible: entryCard.removable
            objectName: "remove"
            iconName: "edit-delete-symbolic"
            tip: qsTr("Remove from startup")
            onClicked: page.remove(entryCard.entryId, entryCard.title)
        }

        LSwitch {
            objectName: "switch"
            checked: entryCard.starts
            enabled: entryCard.changeable
            Accessible.name: entryCard.title
            onToggled: page.setEnabled(entryCard.entryId, checked)
        }
    }

    // Screenshots: --action services shows them unfolded
    Component.onCompleted: {
        if (SettingsApp.testAction === "services")
            servicesShown = true
    }

    // Leaving the page while the message waits: the removal happens now, while the page exists
    Component.onDestruction: {
        if (pending.length > 0)
            SettingsApp.dismissToast()
    }
}
