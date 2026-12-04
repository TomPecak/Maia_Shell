import QtQuick
import QtQuick.Layouts

import LumenFrontend
import Maia.SettingsKit
import Maia.Autostart

// Settings › Startup Apps, laid out like Windows 11's Apps › Startup and GNOME Tweaks' Startup
// Applications: every app that starts when you sign in, each with its switch, and "Add app" by the
// list it adds to. The choices are the XDG autostart entries in ~/.config/autostart, so KDE and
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

    AutostartModel { id: entries }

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
            visible: entries.count === page.pending.length
            iconName: "system-run-symbolic"
            title: qsTr("No startup apps")
            description: qsTr("Apps you add here start when you sign in.")
        }

        Repeater {
            model: entries

            SettingsCard {
                id: entryCard

                // model.*: the role "enabled" would shadow the card's own property
                readonly property string entryId: model.id
                readonly property bool starts: model.enabled
                readonly property bool changeable: model.changeable
                readonly property bool removable: model.removable

                objectName: "entry:" + entryId
                visible: page.pending.indexOf(entryId) < 0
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
        }
    }

    // Leaving the page while the message waits: the removal happens now, while the page exists
    Component.onDestruction: {
        if (pending.length > 0)
            SettingsApp.dismissToast()
    }
}
