pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

import LumenFrontend
import Maia.SettingsKit
import Maia.Apps

// Settings › Default Apps, laid out like GNOME's Default Apps panel (and KDE's Default
// Applications): one row for each kind, the application that opens it now and the others that
// can. A choice is the user's default for every type of the kind (mimeapps.list through the apps
// service; the web browser takes http, https and HTML pages). The terminal is the one of
// kdeglobals, which KDE's programs read too.
SettingsPage {
    id: page

    title: qsTr("Default Apps")

    // The kinds: their name, the type that stands for them, and every type a choice sets
    readonly property var kinds: [
        { key: "web", title: qsTr("Web browser"), query: "x-scheme-handler/https",
          types: ["x-scheme-handler/http", "x-scheme-handler/https", "text/html"] },
        { key: "mail", title: qsTr("Email"), query: "x-scheme-handler/mailto", types: ["x-scheme-handler/mailto"] },
        { key: "files", title: qsTr("Files"), query: "inode/directory", types: ["inode/directory"] },
        { key: "music", title: qsTr("Music"), query: "audio/mpeg",
          types: ["audio/mpeg", "audio/flac", "audio/x-vorbis+ogg", "audio/x-wav", "audio/mp4"] },
        { key: "video", title: qsTr("Videos"), query: "video/mp4",
          types: ["video/mp4", "video/x-matroska", "video/webm", "video/x-msvideo"] },
        { key: "images", title: qsTr("Photos"), query: "image/jpeg",
          types: ["image/jpeg", "image/png", "image/gif", "image/webp"] },
        { key: "pdf", title: qsTr("PDF documents"), query: "application/pdf", types: ["application/pdf"] },
        { key: "text", title: qsTr("Text editor"), query: "text/plain", types: ["text/plain"] }
    ]

    // key → { current, apps: [{ id, name, icon }] }, as the service answered
    property var choices: ({})

    function load(kind) {
        Apps.appsFor(kind.query, (defaultApp, apps) => {
            const next = Object.assign({}, page.choices)
            next[kind.key] = { current: defaultApp, apps: apps }
            page.choices = next
        })
    }

    function loadAll() {
        for (const kind of kinds)
            load(kind)
    }

    // Every type of the kind, one after another; the row is read again at the end
    function choose(kind, appId) {
        let left = kind.types.length
        for (const type of kind.types) {
            Apps.setDefault(type, appId, error => {
                if (error.length > 0)
                    SettingsApp.toast(error)
                if (--left === 0)
                    page.load(kind)
            })
        }
    }

    Component.onCompleted: loadAll()

    Connections {
        target: Apps

        function onConnectedChanged() {
            if (Apps.connected)
                page.loadAll()
        }
        // An application installed or removed
        function onAppsChanged() { page.loadAll() }
    }

    EmptyState {
        visible: !Apps.connected
        iconName: "applications-other-symbolic"
        title: qsTr("Default apps unavailable")
        description: qsTr("The apps service (maia-apps-service) is not running.")
    }

    SettingsGroup {
        visible: Apps.connected
        title: qsTr("Apps for")

        Repeater {
            model: page.kinds

            delegate: ChoiceCard {
                required property var modelData

                kind: modelData
                choice: page.choices[modelData.key] || ({ current: "", apps: [] })
            }
        }
    }

    SettingsGroup {
        visible: Apps.connected
        title: qsTr("Terminal")

        SettingsCard {
            readonly property var current: Apps.terminals.find(t => t.id === Apps.defaultTerminal) || ({})

            appIcon: true
            iconName: current.icon || "utilities-terminal"
            title: qsTr("Terminal")
            description: Apps.terminals.length === 0 ? qsTr("No terminal is installed")
                                                     : qsTr("Opens for “Open in Terminal” and for programs that run in a terminal")

            ComboField {
                id: terminalField

                enabled: Apps.terminals.length > 1
                model: Apps.terminals.map(t => ({ text: t.name, value: t.id }))
                value: Apps.defaultTerminal
                onActivated: Apps.setDefaultTerminal(currentValue, error => {
                    if (error.length > 0) {
                        SettingsApp.toast(error)
                        // Not saved: the terminal in force again
                        terminalField.showValue()
                    }
                })
            }
        }
    }

    // One kind: the application that opens it, and the choice of another one
    component ChoiceCard: SettingsCard {
        id: card

        property var kind
        property var choice
        readonly property var current: choice.apps.find(a => a.id === choice.current) || ({})

        appIcon: true
        iconName: current.icon || "application-x-executable"
        title: kind.title
        description: choice.apps.length === 0 ? qsTr("No application opens it") : ""

        ComboField {
            enabled: card.choice.apps.length > 0
            // The current one first in the list when there is none yet: "Choose an app"
            model: (card.choice.current.length > 0 ? [] : [{ text: qsTr("Choose an app"), value: "" }])
                   .concat(card.choice.apps.map(a => ({ text: a.name, value: a.id })))
            value: card.choice.current
            onActivated: {
                if (currentValue.length > 0 && currentValue !== card.choice.current)
                    page.choose(card.kind, currentValue)
            }
        }
    }
}
