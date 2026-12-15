import QtQuick
import QtQuick.Effects
import org.kde.layershell 1.0 as LayerShell
import org.kde.kirigami as Kirigami

import Maia.Apps
import Maia.Backend
import Maia.Power as Power
import Maia.Network as Network

// Console: a frontend of Maia after the PS5's home screen, a demo of the look and the feel. One
// window over the whole screen (the overlay layer, the keyboard its own), in the server process;
// nothing starts for real (a game "starts" and comes back).
//
// Keyboard: Left / Right along a row, Up / Down between the rows (the tabs, the games, the
// buttons, the activities), Enter chooses, Escape goes back. Home (or F1) opens the control center
// (the time, the battery, Wi-Fi, another interface). Escape on the home screen offers the other
// frontends of Maia (MFrontendModel).
//
// Real data: the games installed (desktop entries of the category Game), the Media tab's
// applications (AudioVideo), the battery, Wi-Fi. The covers of the well known games are in
// assets/covers (Steam's art, for the demo only).
Window {
    id: root

    readonly property real u: height / 1080
    readonly property url covers: Qt.resolvedUrl("../assets/covers/")
    readonly property color accent: "#2f7cf6"

    // The library: the well known games (covers) and the ones installed (their icons)
    readonly property var famous: [
        { key: "eldenring", title: "Elden Ring", genre: "Action RPG", hours: 142, progress: 0.64, tint: "#c9a45c" },
        { key: "cyberpunk", title: "Cyberpunk 2077", genre: "Open world RPG", hours: 88, progress: 0.41, tint: "#f5e642" },
        { key: "bg3", title: "Baldur's Gate 3", genre: "Role-playing", hours: 210, progress: 0.87, tint: "#b0302c" },
        { key: "godofwar", title: "God of War", genre: "Action adventure", hours: 37, progress: 0.52, tint: "#8fb3d9" },
        { key: "witcher3", title: "The Witcher 3", genre: "Open world RPG", hours: 301, progress: 0.95, tint: "#cfd6d9" },
        { key: "rdr2", title: "Red Dead Redemption 2", genre: "Western adventure", hours: 76, progress: 0.33, tint: "#c0392b" },
        { key: "hades", title: "Hades", genre: "Roguelike", hours: 64, progress: 0.71, tint: "#e0582b" },
        { key: "hollowknight", title: "Hollow Knight", genre: "Metroidvania", hours: 45, progress: 0.58, tint: "#9ab8d6" },
        { key: "stardew", title: "Stardew Valley", genre: "Farming sim", hours: 120, progress: 0.49, tint: "#7fbf4d" },
        { key: "portal2", title: "Portal 2", genre: "Puzzle", hours: 18, progress: 1.0, tint: "#4fa3e0" },
        { key: "celeste", title: "Celeste", genre: "Platformer", hours: 22, progress: 0.8, tint: "#e66fa8" },
        { key: "doometernal", title: "DOOM Eternal", genre: "Shooter", hours: 31, progress: 0.46, tint: "#e2401c" }
    ]
    property var installed: []
    property var media: []
    readonly property var games: tab === 0 ? famous.concat(installed) : media

    // Where the keyboard is: "tabs", "row", "actions", "cards"; overlays: "control", "exit"
    property string zone: "row"
    property int tab: 0
    property int current: 0
    property int action: 0
    property int card: 0
    property int controlIndex: 0
    property bool booted: false
    property bool starting: false
    readonly property var game: games.length > 0 ? games[Math.min(current, games.length - 1)] : null

    function coverOf(g) {
        return g && g.key ? covers + g.key + "-cover.jpg" : ""
    }
    function heroOf(g) {
        return g && g.key ? covers + g.key + "-hero.jpg" : ""
    }

    width: Screen.width
    height: Screen.height
    visible: true
    color: "black"
    flags: Qt.FramelessWindowHint

    LayerShell.Window.scope: "maia-console"
    LayerShell.Window.layer: LayerShell.Window.LayerOverlay
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorBottom
                               | LayerShell.Window.AnchorLeft | LayerShell.Window.AnchorRight
    LayerShell.Window.exclusionZone: -1
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityExclusive

    // --- Real data ---

    AppsModel {
        id: allApps
    }

    // The installed games and the media applications, from the catalog of the apps service
    function readApps() {
        const g = [], m = []
        for (let i = 0; i < allApps.count; ++i) {
            const app = allApps.get(i)
            const categories = (app.categories || []).join(";")
            const entry = { id: app.id, title: app.name, genre: app.genericName || "Game", icon: app.icon,
                            hours: (i * 7) % 40 + 2, progress: ((i * 37) % 100) / 100, tint: "#5a6cff" }
            if (categories.indexOf("Game") >= 0)
                g.push(entry)
            else if (categories.indexOf("AudioVideo") >= 0 || categories.indexOf("Video") >= 0 || categories.indexOf("Audio") >= 0)
                m.push(Object.assign({}, entry, { genre: app.genericName || "Media", tint: "#9a4dff" }))
        }
        installed = g
        media = m.slice(0, 12)
    }

    Connections {
        target: allApps
        function onCountChanged() { root.readApps() }
    }

    Network.WifiStatus {
        id: wifi
    }

    Component.onCompleted: {
        readApps()
        boot.start()
        keys.forceActiveFocus()
    }

    // --- Keyboard ---

    Item {
        id: keys

        focus: true

        Keys.onPressed: event => {
            if (!root.booted || root.starting) {
                event.accepted = true
                return
            }
            const k = event.key
            if (k === Qt.Key_Home || k === Qt.Key_F1) {
                root.zone = root.zone === "control" ? "row" : "control"
                root.controlIndex = 0
            } else if (root.zone === "exit") {
                if (k === Qt.Key_Left) exitDialog.choice = Math.max(0, exitDialog.choice - 1)
                else if (k === Qt.Key_Right) exitDialog.choice = Math.min(exitDialog.choices.length - 1, exitDialog.choice + 1)
                else if (k === Qt.Key_Return || k === Qt.Key_Enter) exitDialog.choose()
                else if (k === Qt.Key_Escape) root.zone = "row"
            } else if (root.zone === "control") {
                if (k === Qt.Key_Left) root.controlIndex = Math.max(0, root.controlIndex - 1)
                else if (k === Qt.Key_Right) root.controlIndex = Math.min(controlRow.count - 1, root.controlIndex + 1)
                else if (k === Qt.Key_Return || k === Qt.Key_Enter) { if (root.controlIndex === controlRow.count - 1) exitDialog.ask() }
                else if (k === Qt.Key_Escape || k === Qt.Key_Up) root.zone = "row"
            } else if (root.zone === "tabs") {
                if (k === Qt.Key_Left || k === Qt.Key_Right) { root.tab = 1 - root.tab; root.current = 0 }
                else if (k === Qt.Key_Down || k === Qt.Key_Return || k === Qt.Key_Enter) root.zone = "row"
                else if (k === Qt.Key_Escape) exitDialog.ask()
            } else if (root.zone === "row") {
                if (k === Qt.Key_Left) root.current = Math.max(0, root.current - 1)
                else if (k === Qt.Key_Right) root.current = Math.min(root.games.length - 1, root.current + 1)
                else if (k === Qt.Key_Up) root.zone = "tabs"
                else if (k === Qt.Key_Down || k === Qt.Key_Return || k === Qt.Key_Enter) { root.zone = "actions"; root.action = 0 }
                else if (k === Qt.Key_Escape) exitDialog.ask()
            } else if (root.zone === "actions") {
                if (k === Qt.Key_Left) root.action = Math.max(0, root.action - 1)
                else if (k === Qt.Key_Right) root.action = Math.min(2, root.action + 1)
                else if (k === Qt.Key_Up || k === Qt.Key_Escape) root.zone = "row"
                else if (k === Qt.Key_Down) { root.zone = "cards"; root.card = 0 }
                else if ((k === Qt.Key_Return || k === Qt.Key_Enter) && root.action === 0) launch.start()
            } else if (root.zone === "cards") {
                if (k === Qt.Key_Left) root.card = Math.max(0, root.card - 1)
                else if (k === Qt.Key_Right) root.card = Math.min(3, root.card + 1)
                else if (k === Qt.Key_Up || k === Qt.Key_Escape) root.zone = "actions"
            }
            event.accepted = true
        }
    }

    // --- The background: the game's art, crossfading, slowly drifting ---

    Item {
        id: stage

        anchors.fill: parent
        opacity: 0

        Repeater {
            model: 2

            delegate: Image {
                id: art

                required property int index
                // Two layers take turns: the new art fades in over the old one
                readonly property bool front: backdrop.front === index

                // The top of the screen, as the PS5 does (the art is wide and not tall)
                width: parent.width
                height: parent.height * 0.8
                fillMode: Image.PreserveAspectCrop
                verticalAlignment: Image.AlignTop
                transformOrigin: Item.Top
                source: index === 0 ? backdrop.sourceA : backdrop.sourceB
                asynchronous: true
                opacity: front && status === Image.Ready ? 1 : 0
                scale: drift.value
                Behavior on opacity { NumberAnimation { duration: 700; easing.type: Easing.InOutQuad } }
            }
        }

        // A color wash of the game for the installed ones (no art)
        Rectangle {
            anchors.fill: parent
            opacity: root.game && !root.game.key ? 1 : 0
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: Qt.darker(root.game ? root.game.tint : "#000000", 2.6) }
                GradientStop { position: 1; color: Qt.darker(root.game ? root.game.tint : "#000000", 1.3) }
            }
            Behavior on opacity { NumberAnimation { duration: 600 } }
        }

        // Shades: the left side and the bottom darker, so the text reads over any art
        Rectangle {
            anchors.fill: parent
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: Qt.rgba(0, 0, 0, 0.82) }
                GradientStop { position: 0.55; color: Qt.rgba(0, 0, 0, 0.35) }
                GradientStop { position: 1; color: Qt.rgba(0, 0, 0, 0.1) }
            }
        }
        Rectangle {
            anchors.fill: parent
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.rgba(0, 0, 0, 0.55) }
                GradientStop { position: 0.3; color: Qt.rgba(0, 0, 0, 0) }
                GradientStop { position: 0.5; color: Qt.rgba(0, 0, 0, 0.15) }
                GradientStop { position: 0.8; color: Qt.rgba(0, 0, 0, 0.88) }
                GradientStop { position: 1; color: "black" }
            }
        }

        // Light drifting over everything, as the PS5's particles
        Repeater {
            model: 14

            delegate: Rectangle {
                id: mote

                required property int index
                readonly property real size: (8 + (index * 13) % 22) * root.u

                width: size
                height: size
                radius: size / 2
                color: "white"
                opacity: 0.05 + (index % 5) * 0.025
                x: ((index * 397) % 1000) / 1000 * root.width
                y: root.height

                layer.enabled: true
                layer.effect: MultiEffect { blurEnabled: true; blur: 0.8; blurMax: 16 }

                SequentialAnimation on y {
                    loops: Animation.Infinite
                    PauseAnimation { duration: (mote.index * 900) % 7000 }
                    NumberAnimation {
                        from: root.height + 40
                        to: -40
                        duration: 16000 + (mote.index * 1700) % 9000
                        easing.type: Easing.Linear
                    }
                }
            }
        }

        // --- Top bar: the tabs; the user, the time, Wi-Fi, the battery ---

        Row {
            x: 96 * root.u
            y: 44 * root.u
            spacing: 40 * root.u

            Repeater {
                model: [qsTr("Games"), qsTr("Media")]

                delegate: Item {
                    required property int index
                    required property string modelData
                    readonly property bool chosen: root.tab === index

                    width: label.implicitWidth
                    height: label.implicitHeight + 10 * root.u

                    Text {
                        id: label

                        text: modelData
                        color: "white"
                        opacity: parent.chosen ? 1 : 0.55
                        font.pixelSize: 30 * root.u
                        font.weight: parent.chosen ? Font.DemiBold : Font.Normal
                        Behavior on opacity { NumberAnimation { duration: 200 } }
                    }
                    Rectangle {
                        anchors.bottom: parent.bottom
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: parent.chosen && root.zone === "tabs" ? parent.width : 0
                        height: 3 * root.u
                        radius: height / 2
                        color: "white"
                        Behavior on width { NumberAnimation { duration: 250; easing.type: Easing.OutCubic } }
                    }
                }
            }
        }

        Row {
            anchors.right: parent.right
            anchors.rightMargin: 72 * root.u
            y: 40 * root.u
            spacing: 28 * root.u

            StatusGlyph { source: "network-wireless-signal-" + ["none", "weak", "ok", "good", "excellent"][Math.max(0, Math.min(4, wifi.signalLevel))] + "-symbolic"; visible: wifi.connected }
            Row {
                spacing: 8 * root.u
                visible: Power.Power.hasBattery
                anchors.verticalCenter: parent.verticalCenter

                StatusGlyph { source: "battery-" + String(Math.round(Power.Power.batteryPercentage / 10) * 10).padStart(3, "0") + (Power.Power.charging ? "-charging" : "") + "-symbolic" }
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: Math.round(Power.Power.batteryPercentage) + "%"
                    color: "white"
                    font.pixelSize: 22 * root.u
                }
            }
            Text {
                id: clockText

                property date now: new Date()

                anchors.verticalCenter: parent.verticalCenter
                text: Qt.formatTime(now, "HH:mm")
                color: "white"
                font.pixelSize: 26 * root.u
                font.weight: Font.DemiBold

                Timer {
                    interval: 1000
                    running: true
                    repeat: true
                    onTriggered: clockText.now = new Date()
                }
            }
            // The player: an initial in a ring of the accent
            Rectangle {
                width: 52 * root.u
                height: width
                radius: width / 2
                color: "#1d2433"
                border.width: 3 * root.u
                border.color: root.accent

                Text {
                    anchors.centerIn: parent
                    text: "M"
                    color: "white"
                    font.pixelSize: 24 * root.u
                    font.weight: Font.Bold
                }
            }
        }

        // --- The row of games: the chosen tile larger, its title beside it ---

        ListView {
            id: row

            readonly property real small: 136 * root.u
            readonly property real big: 210 * root.u

            x: 96 * root.u
            y: 128 * root.u
            width: parent.width - x
            height: big + 60 * root.u
            orientation: ListView.Horizontal
            spacing: 20 * root.u
            model: root.games
            currentIndex: root.current
            interactive: false
            highlightMoveDuration: 380
            highlightMoveVelocity: -1
            preferredHighlightBegin: 0
            preferredHighlightEnd: big
            highlightRangeMode: ListView.StrictlyEnforceRange

            delegate: Item {
                id: tile

                required property int index
                required property var modelData
                readonly property bool chosen: index === root.current
                readonly property bool focusedHere: chosen && root.zone === "row"

                width: chosen ? row.big : row.small
                height: row.big
                Behavior on width { NumberAnimation { duration: 380; easing.type: Easing.OutCubic } }

                Item {
                    id: tileBox

                    width: tile.width
                    height: tile.width
                    y: 0

                    // The glow of the focused tile
                    RectangularShadow {
                        anchors.fill: cover
                        radius: cover.radius
                        blur: 36 * root.u
                        spread: 2 * root.u
                        color: tile.modelData.tint
                        opacity: tile.focusedHere ? 0.7 : 0
                        Behavior on opacity { NumberAnimation { duration: 300 } }
                    }

                    Rectangle {
                        id: cover

                        anchors.fill: parent
                        radius: 18 * root.u
                        color: Qt.darker(tile.modelData.tint, 1.8)
                        clip: true

                        Image {
                            id: coverImage

                            anchors.fill: parent
                            source: root.coverOf(tile.modelData)
                            fillMode: Image.PreserveAspectCrop
                            verticalAlignment: Image.AlignTop
                            asynchronous: true
                            visible: false
                        }
                        MultiEffect {
                            anchors.fill: parent
                            source: coverImage
                            maskEnabled: true
                            maskSource: tileMask
                            visible: tile.modelData.key !== undefined
                        }
                        Item {
                            id: tileMask

                            anchors.fill: parent
                            layer.enabled: true
                            visible: false

                            Rectangle {
                                anchors.fill: parent
                                radius: 18 * root.u
                            }
                        }

                        // An installed game: its icon on a color of its own
                        Kirigami.Icon {
                            anchors.centerIn: parent
                            width: parent.width * 0.55
                            height: width
                            source: tile.modelData.icon || ""
                            visible: tile.modelData.key === undefined
                        }
                    }

                    // The ring of the focus
                    Rectangle {
                        anchors.fill: cover
                        anchors.margins: -6 * root.u
                        radius: cover.radius + 6 * root.u
                        color: "transparent"
                        border.width: 3 * root.u
                        border.color: "white"
                        opacity: tile.focusedHere ? 1 : 0
                        Behavior on opacity { NumberAnimation { duration: 200 } }
                    }
                }
            }
        }

        // The chosen game's title beside its tile
        Text {
            x: 96 * root.u + row.big + 28 * root.u
            y: 128 * root.u + row.big - height
            text: root.game ? root.game.title : ""
            color: "white"
            opacity: root.zone === "row" ? 1 : 0
            font.pixelSize: 26 * root.u
            font.weight: Font.DemiBold
            style: Text.Raised
            styleColor: Qt.rgba(0, 0, 0, 0.4)
            Behavior on opacity { NumberAnimation { duration: 200 } }
        }

        // --- The game: its title, what it is, the buttons ---

        Column {
            id: info

            x: 96 * root.u
            y: root.zone === "cards" ? 420 * root.u : 500 * root.u
            spacing: 18 * root.u
            Behavior on y { NumberAnimation { duration: 400; easing.type: Easing.OutCubic } }

            Text {
                id: bigTitle

                text: root.game ? root.game.title : ""
                color: "white"
                font.pixelSize: 84 * root.u
                font.weight: Font.Black
                font.letterSpacing: -1
                layer.enabled: true
                layer.effect: MultiEffect { shadowEnabled: true; shadowBlur: 0.8; shadowOpacity: 0.6; shadowVerticalOffset: 4 }

                onTextChanged: titleIn.restart()

                ParallelAnimation {
                    id: titleIn

                    NumberAnimation { target: bigTitle; property: "opacity"; from: 0; to: 1; duration: 420; easing.type: Easing.OutCubic }
                    NumberAnimation { target: bigTitle; property: "x"; from: 24 * root.u; to: 0; duration: 520; easing.type: Easing.OutCubic }
                }
            }

            Row {
                spacing: 24 * root.u

                Text {
                    text: root.game ? root.game.genre : ""
                    color: Qt.rgba(1, 1, 1, 0.8)
                    font.pixelSize: 24 * root.u
                }
                Text {
                    visible: root.tab === 0
                    text: root.game ? qsTr("%1 hours played").arg(root.game.hours) : ""
                    color: Qt.rgba(1, 1, 1, 0.6)
                    font.pixelSize: 24 * root.u
                }
            }

            // Trophies: how far the player got
            Row {
                spacing: 14 * root.u
                visible: root.tab === 0

                Kirigami.Icon {
                    width: 26 * root.u
                    height: width
                    source: "games-highscores"
                    isMask: true
                    color: "#f5c542"
                    anchors.verticalCenter: parent.verticalCenter
                }
                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: 320 * root.u
                    height: 8 * root.u
                    radius: height / 2
                    color: Qt.rgba(1, 1, 1, 0.18)

                    Rectangle {
                        width: parent.width * (root.game ? root.game.progress : 0)
                        height: parent.height
                        radius: height / 2
                        gradient: Gradient {
                            orientation: Gradient.Horizontal
                            GradientStop { position: 0; color: "#7fd1ff" }
                            GradientStop { position: 1; color: root.accent }
                        }
                        Behavior on width { NumberAnimation { duration: 600; easing.type: Easing.OutCubic } }
                    }
                }
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: root.game ? Math.round(root.game.progress * 100) + "%" : ""
                    color: "white"
                    font.pixelSize: 22 * root.u
                    font.weight: Font.DemiBold
                }
            }

            Item { width: 1; height: 10 * root.u }

            Row {
                spacing: 20 * root.u

                ActionButton { index: 0; text: root.tab === 0 ? qsTr("Play") : qsTr("Open"); primary: true; wide: true }
                ActionButton { index: 1; glyph: "list-add"; text: "" }
                ActionButton { index: 2; glyph: "overflow-menu"; text: "" }
            }
        }

        // --- Activities: wide cards of the game's art ---

        Row {
            id: cards

            x: 96 * root.u
            // Peeking at the bottom; in full when the keyboard comes down to them
            y: root.zone === "cards" ? 760 * root.u : 884 * root.u
            spacing: 24 * root.u
            opacity: root.zone === "cards" ? 1 : 0.75
            Behavior on y { NumberAnimation { duration: 400; easing.type: Easing.OutCubic } }
            Behavior on opacity { NumberAnimation { duration: 300 } }

            Repeater {
                model: [
                    { title: qsTr("Continue"), text: qsTr("Pick up where you left off"), shift: 0.15 },
                    { title: qsTr("Challenge"), text: qsTr("Beat your best time"), shift: 0.4 },
                    { title: qsTr("Trophy hunt"), text: qsTr("3 trophies left nearby"), shift: 0.65 },
                    { title: qsTr("News"), text: qsTr("A new update is out"), shift: 0.9 }
                ]

                delegate: Item {
                    id: activity

                    required property int index
                    required property var modelData
                    readonly property bool focusedHere: root.zone === "cards" && root.card === index

                    width: 360 * root.u
                    height: 180 * root.u
                    scale: focusedHere ? 1.06 : 1
                    Behavior on scale { NumberAnimation { duration: 260; easing.type: Easing.OutCubic } }

                    Rectangle {
                        id: cardBox

                        anchors.fill: parent
                        radius: 16 * root.u
                        color: "#1b1f2a"
                        clip: true

                        Image {
                            anchors.fill: parent
                            source: root.heroOf(root.game)
                            fillMode: Image.PreserveAspectCrop
                            horizontalAlignment: Image.AlignLeft
                            sourceClipRect: Qt.rect(Math.max(0, Math.min(1320, 1920 * activity.modelData.shift - 300)), 0, 600, 620)
                            asynchronous: true
                            opacity: 0.85
                        }
                        Rectangle {
                            anchors.fill: parent
                            gradient: Gradient {
                                GradientStop { position: 0.35; color: "transparent" }
                                GradientStop { position: 1; color: Qt.rgba(0, 0, 0, 0.85) }
                            }
                        }
                        Column {
                            x: 18 * root.u
                            anchors.bottom: parent.bottom
                            anchors.bottomMargin: 16 * root.u
                            spacing: 4 * root.u

                            Text { text: activity.modelData.title; color: "white"; font.pixelSize: 24 * root.u; font.weight: Font.DemiBold }
                            Text { text: activity.modelData.text; color: Qt.rgba(1, 1, 1, 0.75); font.pixelSize: 18 * root.u }
                        }
                    }
                    Rectangle {
                        anchors.fill: parent
                        anchors.margins: -5 * root.u
                        radius: 21 * root.u
                        color: "transparent"
                        border.width: 3 * root.u
                        border.color: "white"
                        opacity: activity.focusedHere ? 1 : 0
                        Behavior on opacity { NumberAnimation { duration: 200 } }
                    }
                }
            }
        }

        // The keys, between the tabs and the status
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            y: 52 * root.u
            text: qsTr("← → Move    ↑ ↓ Rows    Enter Select    Esc Back    Home Control center    Esc on the games: another interface")
            color: Qt.rgba(1, 1, 1, 0.42)
            font.pixelSize: 17 * root.u
        }
    }

    // The art of the chosen game, taking turns between two layers
    QtObject {
        id: backdrop

        property int front: 0
        property url sourceA: ""
        property url sourceB: ""
        readonly property url wanted: root.heroOf(root.game)

        onWantedChanged: {
            if (front === 0) {
                sourceB = wanted
                front = 1
            } else {
                sourceA = wanted
                front = 0
            }
        }
    }

    // The art drifts slowly, back and forth
    QtObject {
        id: drift

        property real value: 1.0

        property SequentialAnimation animation: SequentialAnimation {
            running: true
            loops: Animation.Infinite
            NumberAnimation { target: drift; property: "value"; from: 1.0; to: 1.07; duration: 18000; easing.type: Easing.InOutSine }
            NumberAnimation { target: drift; property: "value"; from: 1.07; to: 1.0; duration: 18000; easing.type: Easing.InOutSine }
        }
    }

    // --- Boot: a light sweeps through, the name, then the home screen ---

    Item {
        id: bootScreen

        anchors.fill: parent

        Rectangle {
            id: sweep

            width: parent.width * 0.6
            height: parent.height * 2
            rotation: 18
            y: -parent.height / 2
            x: -width
            opacity: 0.0
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: "transparent" }
                GradientStop { position: 0.5; color: Qt.rgba(0.35, 0.55, 1, 0.35) }
                GradientStop { position: 1; color: "transparent" }
            }
        }

        Text {
            id: logo

            anchors.centerIn: parent
            text: "MAIA"
            color: "white"
            opacity: 0
            scale: 0.9
            font.pixelSize: 120 * root.u
            font.weight: Font.Light
            font.letterSpacing: 40 * root.u
            layer.enabled: true
            layer.effect: MultiEffect { shadowEnabled: true; shadowColor: root.accent; shadowBlur: 1.0; shadowOpacity: 0.9 }
        }
    }

    SequentialAnimation {
        id: boot

        PauseAnimation { duration: 250 }
        ParallelAnimation {
            NumberAnimation { target: sweep; property: "opacity"; to: 1; duration: 300 }
            NumberAnimation { target: sweep; property: "x"; to: root.width; duration: 1300; easing.type: Easing.InOutCubic }
            SequentialAnimation {
                PauseAnimation { duration: 350 }
                ParallelAnimation {
                    NumberAnimation { target: logo; property: "opacity"; to: 1; duration: 700; easing.type: Easing.OutCubic }
                    NumberAnimation { target: logo; property: "scale"; to: 1; duration: 1400; easing.type: Easing.OutCubic }
                }
            }
        }
        PauseAnimation { duration: 400 }
        ParallelAnimation {
            NumberAnimation { target: logo; property: "opacity"; to: 0; duration: 500; easing.type: Easing.InCubic }
            NumberAnimation { target: logo; property: "scale"; to: 1.15; duration: 500; easing.type: Easing.InCubic }
            NumberAnimation { target: stage; property: "opacity"; to: 1; duration: 900; easing.type: Easing.OutCubic }
        }
        ScriptAction { script: root.booted = true }
    }

    // --- Starting a game: the tile grows into the screen, then the demo says so and comes back ---

    Rectangle {
        id: launchCurtain

        anchors.fill: parent
        color: "black"
        opacity: 0
        visible: opacity > 0

        Image {
            anchors.fill: parent
            source: root.heroOf(root.game)
            fillMode: Image.PreserveAspectCrop
            opacity: 0.5
            scale: launchCurtain.opacity > 0 ? 1.12 : 1
            Behavior on scale { NumberAnimation { duration: 2600; easing.type: Easing.OutCubic } }
        }
        Column {
            anchors.centerIn: parent
            spacing: 26 * root.u

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: root.game ? root.game.title : ""
                color: "white"
                font.pixelSize: 72 * root.u
                font.weight: Font.Black
            }
            // A spinner of three dots
            Row {
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: 14 * root.u

                Repeater {
                    model: 3

                    delegate: Rectangle {
                        id: dot

                        required property int index

                        width: 14 * root.u
                        height: width
                        radius: width / 2
                        color: "white"
                        opacity: 0.3

                        SequentialAnimation on opacity {
                            loops: Animation.Infinite
                            running: root.starting
                            PauseAnimation { duration: dot.index * 180 }
                            NumberAnimation { to: 1; duration: 300 }
                            NumberAnimation { to: 0.3; duration: 300 }
                            PauseAnimation { duration: (2 - dot.index) * 180 }
                        }
                    }
                }
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: qsTr("Demo: games do not start here")
                color: Qt.rgba(1, 1, 1, 0.6)
                font.pixelSize: 22 * root.u
            }
        }
    }

    SequentialAnimation {
        id: launch

        ScriptAction { script: root.starting = true }
        NumberAnimation { target: launchCurtain; property: "opacity"; to: 1; duration: 450; easing.type: Easing.OutCubic }
        PauseAnimation { duration: 2400 }
        NumberAnimation { target: launchCurtain; property: "opacity"; to: 0; duration: 500; easing.type: Easing.InOutCubic }
        ScriptAction { script: root.starting = false }
    }

    // --- The control center: a strip from the bottom ---

    Rectangle {
        anchors.fill: parent
        color: "black"
        opacity: root.zone === "control" || root.zone === "exit" ? 0.55 : 0
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 250 } }
    }

    Rectangle {
        id: control

        readonly property bool open: root.zone === "control"

        width: parent.width
        height: 300 * root.u
        y: open ? parent.height - height : parent.height
        color: Qt.rgba(0.07, 0.08, 0.11, 0.96)
        Behavior on y { NumberAnimation { duration: 380; easing.type: Easing.OutCubic } }

        Row {
            id: controlRowItem

            anchors.centerIn: parent
            spacing: 28 * root.u

            Repeater {
                id: controlRow

                model: [
                    { glyph: "clock", title: Qt.formatTime(clockText.now, "HH:mm"), text: Qt.formatDate(clockText.now, "dddd, d MMMM") },
                    { glyph: "battery-100-symbolic", title: Power.Power.hasBattery ? Math.round(Power.Power.batteryPercentage) + "%" : qsTr("Mains"), text: Power.Power.charging ? qsTr("Charging") : qsTr("Battery") },
                    { glyph: "network-wireless-signal-excellent-symbolic", title: wifi.connected ? wifi.networkName : qsTr("Offline"), text: qsTr("Wi-Fi") },
                    { glyph: "view-grid-symbolic", title: qsTr("Switch"), text: qsTr("Another interface") }
                ]

                delegate: Rectangle {
                    id: controlCard

                    required property int index
                    required property var modelData
                    readonly property bool focusedHere: control.open && root.controlIndex === index

                    width: 300 * root.u
                    height: 170 * root.u
                    radius: 22 * root.u
                    color: focusedHere ? "white" : Qt.rgba(1, 1, 1, 0.08)
                    scale: focusedHere ? 1.05 : 1
                    Behavior on color { ColorAnimation { duration: 180 } }
                    Behavior on scale { NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }

                    Column {
                        anchors.left: parent.left
                        anchors.leftMargin: 24 * root.u
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: 8 * root.u

                        Kirigami.Icon {
                            width: 34 * root.u
                            height: width
                            source: controlCard.modelData.glyph
                            color: controlCard.focusedHere ? "black" : "white"
                            isMask: true
                        }
                        Text {
                            text: controlCard.modelData.title
                            color: controlCard.focusedHere ? "black" : "white"
                            font.pixelSize: 28 * root.u
                            font.weight: Font.DemiBold
                            width: 260 * root.u
                            elide: Text.ElideRight
                        }
                        Text {
                            text: controlCard.modelData.text
                            color: controlCard.focusedHere ? Qt.rgba(0, 0, 0, 0.6) : Qt.rgba(1, 1, 1, 0.6)
                            font.pixelSize: 18 * root.u
                        }
                    }
                }
            }
        }
    }

    // --- Leaving: the other frontends of Maia, or staying ---

    MFrontendModel {
        id: frontendModel
    }

    Rectangle {
        id: exitDialog

        // [{ id, name }]: the other frontends, then staying (id "")
        property var choices: []
        property int choice: 0

        // Opens with "Stay" chosen
        function ask() {
            const list = []
            for (let i = 0; i < frontendModel.rowCount(); ++i) {
                const index = frontendModel.index(i, 0)
                if (!frontendModel.data(index, Qt.UserRole + 5))   // ActiveRole
                    list.push({ id: frontendModel.data(index, Qt.UserRole + 1), name: frontendModel.data(index, Qt.UserRole + 2) })
            }
            list.push({ id: "", name: qsTr("Stay") })
            choices = list
            choice = list.length - 1
            root.zone = "exit"
        }

        function choose() {
            const target = choices[choice]
            root.zone = "row"
            if (target && target.id.length > 0)
                frontendModel.setActiveFrontend(target.id)
        }

        anchors.centerIn: parent
        width: Math.min(parent.width - 160 * root.u, choicesRow.implicitWidth + 120 * root.u)
        height: 320 * root.u
        radius: 28 * root.u
        color: "#15181f"
        border.width: 1
        border.color: Qt.rgba(1, 1, 1, 0.1)
        opacity: root.zone === "exit" ? 1 : 0
        scale: root.zone === "exit" ? 1 : 0.92
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 220 } }
        Behavior on scale { NumberAnimation { duration: 260; easing.type: Easing.OutCubic } }

        Column {
            anchors.centerIn: parent
            spacing: 36 * root.u

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: qsTr("Leave the console")
                color: "white"
                font.pixelSize: 38 * root.u
                font.weight: Font.DemiBold
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: qsTr("Switch to another interface of Maia")
                color: Qt.rgba(1, 1, 1, 0.6)
                font.pixelSize: 22 * root.u
            }
            Row {
                id: choicesRow

                anchors.horizontalCenter: parent.horizontalCenter
                spacing: 20 * root.u

                Repeater {
                    model: exitDialog.choices

                    delegate: Rectangle {
                        required property int index
                        required property var modelData
                        readonly property bool chosen: exitDialog.choice === index

                        width: Math.max(180 * root.u, label.implicitWidth + 60 * root.u)
                        height: 70 * root.u
                        radius: height / 2
                        color: chosen ? "white" : Qt.rgba(1, 1, 1, 0.1)
                        scale: chosen ? 1.06 : 1
                        Behavior on color { ColorAnimation { duration: 150 } }
                        Behavior on scale { NumberAnimation { duration: 200; easing.type: Easing.OutCubic } }

                        Text {
                            id: label

                            anchors.centerIn: parent
                            text: modelData.name
                            color: parent.chosen ? "black" : "white"
                            font.pixelSize: 26 * root.u
                            font.weight: Font.DemiBold
                        }
                    }
                }
            }
        }
    }

    // --- Building blocks ---

    component StatusGlyph: Kirigami.Icon {
        width: 26 * root.u
        height: width
        color: "white"
        isMask: true
        anchors.verticalCenter: parent ? parent.verticalCenter : undefined
    }

    component ActionButton: Rectangle {
        id: button

        required property int index
        property string text
        property string glyph: ""
        property bool primary: false
        property bool wide: false
        readonly property bool focusedHere: root.zone === "actions" && root.action === index

        width: wide ? 260 * root.u : height
        height: 76 * root.u
        radius: height / 2
        color: focusedHere ? "white" : (primary ? Qt.rgba(1, 1, 1, 0.9) : Qt.rgba(1, 1, 1, 0.16))
        scale: focusedHere ? 1.08 : 1
        Behavior on scale { NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
        Behavior on color { ColorAnimation { duration: 150 } }

        RectangularShadow {
            anchors.fill: parent
            radius: parent.radius
            blur: 30 * root.u
            color: "white"
            opacity: button.focusedHere ? 0.35 : 0
            z: -1
            Behavior on opacity { NumberAnimation { duration: 220 } }
        }

        Text {
            anchors.centerIn: parent
            visible: button.text.length > 0
            text: button.text
            color: "black"
            font.pixelSize: 28 * root.u
            font.weight: Font.Bold
        }
        Kirigami.Icon {
            anchors.centerIn: parent
            visible: button.glyph.length > 0
            width: 32 * root.u
            height: width
            source: button.glyph
            isMask: true
            color: button.focusedHere ? "black" : "white"
        }
    }
}
