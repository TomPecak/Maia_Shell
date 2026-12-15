import QtQuick
import QtQuick.Effects
import QtQuick.Shapes
import org.kde.layershell 1.0 as LayerShell
import org.kde.kirigami as Kirigami

import Maia.Apps
import Maia.Backend
import Maia.Power as Power
import Maia.Network as Network

// Watch: a frontend of Maia, a smartwatch, a demo of the look and the feel. A round watch in the
// middle of a black screen: its straps, a steel bezel that turns, a crown. One window over the
// whole screen (the overlay layer), in the server process.
//
// Mouse: the wheel turns the bezel (the next watch face, or scrolls the apps and the interfaces),
// dragging swipes (left / right: faces; up: the apps; down: the quick settings), a click on the
// crown goes home (and from the face to the apps). Switch in the quick settings lists the other
// frontends of Maia (MFrontendModel) on the watch; one click goes there.
//
// Real data: the applications (their icons in the honeycomb), the battery, Wi-Fi.
Window {
    id: root

    // The watch: its case, its round screen
    readonly property real caseSize: Math.min(width, height) * 0.66
    readonly property real screenSize: caseSize * 0.78
    // "face", "apps", "app", "settings", "switch"
    property string page: "face"
    property int face: 0
    readonly property int faces: 3
    property real bezelAngle: 0
    property var openedApp: null
    property bool torch: false
    property date now: new Date()

    width: Screen.width
    height: Screen.height
    visible: true
    color: "black"
    flags: Qt.FramelessWindowHint

    LayerShell.Window.scope: "maia-watch"
    LayerShell.Window.layer: LayerShell.Window.LayerOverlay
    LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorBottom
                               | LayerShell.Window.AnchorLeft | LayerShell.Window.AnchorRight
    LayerShell.Window.exclusionZone: -1
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityOnDemand

    function home() {
        page = page === "face" ? "apps" : "face"
    }

    function nextFace(step) {
        face = (face + step + faces) % faces
    }

    Timer {
        interval: 1000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: root.now = new Date()
    }

    AppsModel {
        id: allApps
    }

    Network.WifiStatus {
        id: wifi
    }

    Item {
        id: keys

        focus: true
        Component.onCompleted: forceActiveFocus()
        Keys.onEscapePressed: root.page = "face"
        Keys.onLeftPressed: root.nextFace(-1)
        Keys.onRightPressed: root.nextFace(1)
        Keys.onUpPressed: root.page = "apps"
        Keys.onDownPressed: root.page = "settings"
        Keys.onSpacePressed: root.home()
    }

    // The wheel turns the bezel: a click every 15 degrees, as a rotating bezel's detents
    WheelHandler {
        acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
        onWheel: event => {
            const step = event.angleDelta.y > 0 ? -1 : 1
            root.bezelAngle += step * 15
            if (root.page === "face")
                root.nextFace(step)
            else if (root.page === "apps")
                honeycomb.contentY = Math.max(0, Math.min(honeycomb.contentHeight - honeycomb.height, honeycomb.contentY + step * root.screenSize * 0.12))
            else if (root.page === "switch")
                switcher.contentY = Math.max(0, Math.min(switcher.contentHeight - switcher.height, switcher.contentY + step * root.screenSize * 0.12))
        }
    }

    // A soft light behind the watch
    Rectangle {
        anchors.centerIn: watch
        width: root.caseSize * 1.8
        height: width
        radius: width / 2
        opacity: 0.5
        gradient: Gradient {
            GradientStop { position: 0; color: "#141a2a" }
            GradientStop { position: 1; color: "black" }
        }
        layer.enabled: true
        layer.effect: MultiEffect { blurEnabled: true; blur: 1.0; blurMax: 64 }
    }

    Item {
        id: watch

        anchors.centerIn: parent
        width: root.caseSize
        height: root.caseSize

        // --- Straps ---

        Repeater {
            model: 2

            delegate: Rectangle {
                required property int index

                x: (watch.width - width) / 2
                width: watch.width * 0.56
                height: root.height
                y: index === 0 ? -root.height + watch.height * 0.25 : watch.height * 0.75
                radius: width * 0.12
                gradient: Gradient {
                    orientation: Gradient.Horizontal
                    GradientStop { position: 0; color: "#0d0f14" }
                    GradientStop { position: 0.15; color: "#1d212b" }
                    GradientStop { position: 0.5; color: "#262b36" }
                    GradientStop { position: 0.85; color: "#1d212b" }
                    GradientStop { position: 1; color: "#0d0f14" }
                }

                // The holes of the lower strap
                Column {
                    visible: parent.index === 1
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: root.caseSize * 0.32
                    spacing: root.caseSize * 0.05

                    Repeater {
                        model: 5

                        delegate: Rectangle {
                            width: root.caseSize * 0.035
                            height: width
                            radius: width / 2
                            color: "#07080b"
                            border.width: 1
                            border.color: "#323846"
                        }
                    }
                }
            }
        }

        // --- The case: brushed steel, its shadow ---

        RectangularShadow {
            anchors.fill: caseRing
            radius: width / 2
            blur: 60
            offset.y: 20
            color: Qt.rgba(0, 0, 0, 0.9)
        }

        Shape {
            id: caseRing

            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer

            ShapePath {
                strokeWidth: 0
                strokeColor: "transparent"
                fillGradient: ConicalGradient {
                    centerX: watch.width / 2
                    centerY: watch.height / 2
                    angle: 30
                    GradientStop { position: 0.0; color: "#e9edf2" }
                    GradientStop { position: 0.12; color: "#7a818c" }
                    GradientStop { position: 0.25; color: "#d5dae1" }
                    GradientStop { position: 0.4; color: "#5d636d" }
                    GradientStop { position: 0.55; color: "#c4cad2" }
                    GradientStop { position: 0.7; color: "#6b717b" }
                    GradientStop { position: 0.85; color: "#dfe3e8" }
                    GradientStop { position: 1.0; color: "#e9edf2" }
                }
                PathAngleArc {
                    centerX: watch.width / 2
                    centerY: watch.height / 2
                    radiusX: watch.width / 2
                    radiusY: watch.height / 2
                    startAngle: 0
                    sweepAngle: 360
                }
            }
        }

        // The crown at three o'clock, knurled; a click goes home
        Rectangle {
            id: crown

            x: watch.width - width * 0.3
            y: watch.height / 2 - height / 2
            width: root.caseSize * 0.07
            height: root.caseSize * 0.16
            radius: width * 0.35
            z: -1
            scale: crownArea.pressed ? 0.94 : 1
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: "#6b717b" }
                GradientStop { position: 0.5; color: "#e3e7ec" }
                GradientStop { position: 1; color: "#8a919b" }
            }
            Behavior on scale { NumberAnimation { duration: 90 } }

            Column {
                anchors.centerIn: parent
                spacing: crown.height * 0.06

                Repeater {
                    model: 9

                    delegate: Rectangle {
                        width: crown.width * 0.6
                        height: 1.5
                        color: Qt.rgba(0, 0, 0, 0.35)
                    }
                }
            }

            MouseArea {
                id: crownArea

                anchors.fill: parent
                anchors.margins: -10
                cursorShape: Qt.PointingHandCursor
                onClicked: root.home()
            }
        }

        // --- The bezel: black with a minute scale, it turns with the wheel ---

        Item {
            id: bezel

            anchors.centerIn: parent
            width: root.caseSize * 0.93
            height: width
            rotation: root.bezelAngle

            Behavior on rotation { NumberAnimation { duration: 260; easing.type: Easing.OutBack; easing.overshoot: 2 } }

            Rectangle {
                anchors.fill: parent
                radius: width / 2
                gradient: Gradient {
                    GradientStop { position: 0; color: "#2a2e36" }
                    GradientStop { position: 1; color: "#0b0c10" }
                }
                border.width: 2
                border.color: "#3a3f4a"
            }

            Repeater {
                model: 60

                delegate: Item {
                    required property int index

                    anchors.fill: parent
                    rotation: index * 6

                    Rectangle {
                        // A number takes the place of its tick
                        visible: parent.index % 10 !== 0 || parent.index === 0
                        anchors.horizontalCenter: parent.horizontalCenter
                        y: bezel.width * 0.018
                        width: parent.index % 5 === 0 ? 3 : 1.5
                        height: parent.index % 5 === 0 ? bezel.width * 0.035 : bezel.width * 0.018
                        color: parent.index === 0 ? "#ff5b3a" : Qt.rgba(1, 1, 1, parent.index % 5 === 0 ? 0.85 : 0.45)
                    }
                    Text {
                        visible: parent.index % 10 === 0 && parent.index !== 0
                        anchors.horizontalCenter: parent.horizontalCenter
                        y: bezel.width * 0.006
                        text: parent.index
                        color: Qt.rgba(1, 1, 1, 0.85)
                        font.pixelSize: bezel.width * 0.032
                        font.weight: Font.DemiBold
                    }
                }
            }
        }

        // --- The screen: round, everything inside it is clipped to the circle ---

        Item {
            id: screen

            readonly property real size: root.screenSize

            anchors.centerIn: parent
            width: size
            height: size
            layer.enabled: true
            layer.effect: MultiEffect {
                maskEnabled: true
                maskSource: screenMask
                maskThresholdMin: 0.5
                maskSpreadAtMin: 0.02
            }

            Rectangle {
                anchors.fill: parent
                color: "black"
            }

            // --- Watch faces ---

            Item {
                id: faceStack

                anchors.fill: parent
                opacity: root.page === "face" ? 1 : 0
                scale: root.page === "face" ? 1 : (root.page === "apps" ? 1.25 : 0.9)
                visible: opacity > 0
                Behavior on opacity { NumberAnimation { duration: 320; easing.type: Easing.OutCubic } }
                Behavior on scale { NumberAnimation { duration: 420; easing.type: Easing.OutCubic } }

                ChronoFace { anchors.fill: parent; shown: root.face === 0 }
                RingsFace { anchors.fill: parent; shown: root.face === 1 }
                AuroraFace { anchors.fill: parent; shown: root.face === 2 }

                // Which face it is: shown for a moment after a change
                Row {
                    id: faceDots

                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: screen.size * 0.2
                    spacing: 6
                    opacity: dotsTimer.running ? 1 : 0
                    Behavior on opacity { NumberAnimation { duration: 300 } }

                    Timer {
                        id: dotsTimer

                        interval: 1600
                    }
                    Connections {
                        target: root
                        function onFaceChanged() { dotsTimer.restart() }
                    }

                    Repeater {
                        model: root.faces

                        delegate: Rectangle {
                            required property int index

                            width: index === root.face ? 14 : 6
                            height: 6
                            radius: 3
                            color: Qt.rgba(1, 1, 1, index === root.face ? 0.9 : 0.35)
                            Behavior on width { NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
                        }
                    }
                }
            }

            // --- Apps: a honeycomb, the icons shrink toward the edge ---

            Flickable {
                id: honeycomb

                readonly property real cell: screen.size * 0.2
                readonly property int columns: 6

                anchors.fill: parent
                contentWidth: width
                contentHeight: Math.max(height, (Math.ceil(appRepeater.count / columns) + 2) * cell * 0.87 + height * 0.4)
                opacity: root.page === "apps" ? 1 : 0
                scale: root.page === "apps" ? 1 : (root.page === "app" ? 1.3 : 0.7)
                visible: opacity > 0
                interactive: root.page === "apps"
                boundsBehavior: Flickable.DragOverBounds
                Behavior on opacity { NumberAnimation { duration: 320; easing.type: Easing.OutCubic } }
                Behavior on scale { NumberAnimation { duration: 420; easing.type: Easing.OutCubic } }
                Behavior on contentY { enabled: !honeycomb.moving; NumberAnimation { duration: 240; easing.type: Easing.OutCubic } }

                Component.onCompleted: contentY = Math.max(0, (contentHeight - height) / 3)

                Repeater {
                    id: appRepeater

                    model: allApps

                    delegate: Item {
                        id: bubble

                        required property int index
                        required property string name
                        required property string icon
                        readonly property int rowIndex: Math.floor(index / honeycomb.columns)
                        readonly property int columnIndex: index % honeycomb.columns
                        // Where it is on the round screen, and how big it may be there
                        readonly property real cx: (columnIndex + (rowIndex % 2 ? 0.5 : 0)) * honeycomb.cell + honeycomb.cell * 0.4
                        readonly property real cy: rowIndex * honeycomb.cell * 0.87 + honeycomb.height * 0.2 + honeycomb.cell * 0.5
                        readonly property real distance: Math.hypot(cx - honeycomb.width / 2, cy - honeycomb.contentY - honeycomb.height / 2)
                        readonly property real fit: Math.max(0, Math.min(1, 1 - Math.max(0, distance - screen.size * 0.24) / (screen.size * 0.3)))

                        visible: index < 48
                        x: cx - width / 2
                        y: cy - height / 2
                        width: honeycomb.cell * 0.9
                        height: width
                        scale: 0.2 + 0.8 * fit
                        opacity: 0.25 + 0.75 * fit

                        Rectangle {
                            anchors.fill: parent
                            radius: width / 2
                            gradient: Gradient {
                                GradientStop { position: 0; color: Qt.hsla((bubble.index * 0.137) % 1, 0.55, 0.42, 1) }
                                GradientStop { position: 1; color: Qt.hsla((bubble.index * 0.137) % 1, 0.6, 0.25, 1) }
                            }
                        }
                        Kirigami.Icon {
                            anchors.centerIn: parent
                            width: parent.width * 0.62
                            height: width
                            source: bubble.icon
                        }
                        MouseArea {
                            anchors.fill: parent
                            onClicked: {
                                const p = bubble.mapToItem(screen, bubble.width / 2, bubble.height / 2)
                                appView.origin = p
                                root.openedApp = { name: bubble.name, icon: bubble.icon, hue: (bubble.index * 0.137) % 1 }
                                root.page = "app"
                            }
                        }
                    }
                }
            }

            // --- An app "opens": it grows out of its bubble ---

            Item {
                id: appView

                property point origin: Qt.point(screen.size / 2, screen.size / 2)

                anchors.fill: parent
                opacity: root.page === "app" ? 1 : 0
                scale: root.page === "app" ? 1 : 0.15
                transformOrigin: Item.TopLeft
                visible: opacity > 0
                // Scales from the bubble's place
                transform: Translate {
                    x: root.page === "app" ? 0 : appView.origin.x * (1 - 0.15)
                    y: root.page === "app" ? 0 : appView.origin.y * (1 - 0.15)
                    Behavior on x { NumberAnimation { duration: 420; easing.type: Easing.OutCubic } }
                    Behavior on y { NumberAnimation { duration: 420; easing.type: Easing.OutCubic } }
                }
                Behavior on opacity { NumberAnimation { duration: 300 } }
                Behavior on scale { NumberAnimation { duration: 420; easing.type: Easing.OutCubic } }

                Rectangle {
                    anchors.fill: parent
                    gradient: Gradient {
                        GradientStop { position: 0; color: Qt.hsla(root.openedApp ? root.openedApp.hue : 0, 0.55, 0.32, 1) }
                        GradientStop { position: 1; color: "black" }
                    }
                }
                Column {
                    anchors.centerIn: parent
                    spacing: screen.size * 0.04

                    Kirigami.Icon {
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: screen.size * 0.28
                        height: width
                        source: root.openedApp ? root.openedApp.icon : ""
                    }
                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: screen.size * 0.7
                        horizontalAlignment: Text.AlignHCenter
                        text: root.openedApp ? root.openedApp.name : ""
                        color: "white"
                        font.pixelSize: screen.size * 0.07
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }
                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        text: qsTr("Demo · press the crown")
                        color: Qt.rgba(1, 1, 1, 0.55)
                        font.pixelSize: screen.size * 0.04
                    }
                }
            }

            // --- Quick settings: pulled down over the face ---

            Item {
                id: settings

                anchors.fill: parent
                y: root.page === "settings" ? 0 : -screen.size
                opacity: root.page === "settings" ? 1 : 0
                visible: opacity > 0
                Behavior on y { NumberAnimation { duration: 420; easing.type: Easing.OutCubic } }
                Behavior on opacity { NumberAnimation { duration: 300 } }

                Rectangle {
                    anchors.fill: parent
                    color: "#0b0d12"
                }

                Column {
                    anchors.centerIn: parent
                    spacing: screen.size * 0.035

                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        text: Qt.formatTime(root.now, "HH:mm")
                        color: "white"
                        font.pixelSize: screen.size * 0.06
                        font.weight: Font.DemiBold
                    }

                    Grid {
                        anchors.horizontalCenter: parent.horizontalCenter
                        columns: 3
                        spacing: screen.size * 0.035

                        Toggle {
                            glyph: wifi.connected ? "network-wireless-signal-excellent-symbolic" : "network-wireless-disconnected-symbolic"
                            on: wifi.connected
                            label: wifi.connected ? wifi.networkName : qsTr("Wi-Fi")
                            onColor: "#2f7cf6"
                        }
                        Toggle {
                            glyph: "battery-100-symbolic"
                            on: Power.Power.charging
                            label: Power.Power.hasBattery ? Math.round(Power.Power.batteryPercentage) + "%" : qsTr("Mains")
                            onColor: "#34c759"
                        }
                        Toggle {
                            id: quiet

                            glyph: "notifications-disabled-symbolic"
                            label: qsTr("Quiet")
                            onColor: "#5e5ce6"
                            onClicked: on = !on
                        }
                        Toggle {
                            glyph: "flashlight-on"
                            label: qsTr("Torch")
                            onColor: "#ffd60a"
                            on: root.torch
                            onClicked: root.torch = !root.torch
                        }
                        Toggle {
                            glyph: "weather-clear-night"
                            label: qsTr("Theater")
                            onColor: "#ff9f0a"
                            onClicked: on = !on
                        }
                        Toggle {
                            glyph: "view-grid-symbolic"
                            label: qsTr("Switch")
                            onColor: "#2f7cf6"
                            on: true
                            onClicked: root.page = "switch"
                        }
                    }
                }
            }

            // --- Other interfaces: the frontends of Maia, one click goes there ---

            MFrontendModel {
                id: frontendModel
            }

            Item {
                anchors.fill: parent
                opacity: root.page === "switch" ? 1 : 0
                scale: root.page === "switch" ? 1 : 0.9
                visible: opacity > 0
                Behavior on opacity { NumberAnimation { duration: 300 } }
                Behavior on scale { NumberAnimation { duration: 380; easing.type: Easing.OutCubic } }

                Rectangle {
                    anchors.fill: parent
                    color: "#0b0d12"
                }

                Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: screen.size * 0.12
                    text: qsTr("Interface")
                    color: Qt.rgba(1, 1, 1, 0.6)
                    font.pixelSize: screen.size * 0.045
                    font.weight: Font.DemiBold
                }

                Flickable {
                    id: switcher

                    anchors.fill: parent
                    anchors.topMargin: screen.size * 0.22
                    anchors.bottomMargin: screen.size * 0.12
                    contentHeight: switchColumn.height
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    Behavior on contentY { enabled: !switcher.moving; NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }

                    Column {
                        id: switchColumn

                        anchors.horizontalCenter: parent.horizontalCenter
                        spacing: screen.size * 0.025

                        Repeater {
                            model: frontendModel

                            delegate: Rectangle {
                                id: choice

                                required property string frontendId
                                required property string frontendName
                                required property bool frontendActive

                                width: screen.size * 0.62
                                height: screen.size * 0.12
                                radius: height / 2
                                color: frontendActive ? "#2f7cf6" : (choiceArea.containsMouse ? "#2a2f3a" : "#1c2029")
                                scale: choiceArea.pressed ? 0.95 : 1
                                Behavior on color { ColorAnimation { duration: 150 } }
                                Behavior on scale { NumberAnimation { duration: 120 } }

                                Text {
                                    anchors.centerIn: parent
                                    width: parent.width - parent.height
                                    horizontalAlignment: Text.AlignHCenter
                                    text: choice.frontendName
                                    color: "white"
                                    font.pixelSize: screen.size * 0.048
                                    font.weight: choice.frontendActive ? Font.Bold : Font.Normal
                                    elide: Text.ElideRight
                                }
                                MouseArea {
                                    id: choiceArea

                                    anchors.fill: parent
                                    hoverEnabled: true
                                    onClicked: {
                                        if (!choice.frontendActive)
                                            frontendModel.setActiveFrontend(choice.frontendId)
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // The torch: the whole screen white
            Rectangle {
                anchors.fill: parent
                color: "white"
                opacity: root.torch ? 1 : 0
                visible: opacity > 0
                Behavior on opacity { NumberAnimation { duration: 300 } }

                MouseArea {
                    anchors.fill: parent
                    onClicked: root.torch = false
                }
            }

            // Swipes on the face: left / right the faces, up the apps, down the settings
            DragHandler {
                id: swipe

                // The way the drag went (the handler forgets it when it ends)
                property point moved: Qt.point(0, 0)

                target: null
                enabled: root.page === "face" || root.page === "settings"
                onActiveTranslationChanged: {
                    if (active)
                        moved = activeTranslation
                }
                onActiveChanged: {
                    if (active)
                        return
                    const dx = moved.x, dy = moved.y
                    moved = Qt.point(0, 0)
                    const far = screen.size * 0.12
                    if (root.page === "settings") {
                        if (dy < -far)
                            root.page = "face"
                    } else if (Math.abs(dx) > Math.abs(dy) && Math.abs(dx) > far) {
                        root.nextFace(dx < 0 ? 1 : -1)
                    } else if (dy < -far) {
                        root.page = "apps"
                    } else if (dy > far) {
                        root.page = "settings"
                    }
                }
            }
        }

        // The glass: a soft glare over the screen
        Rectangle {
            anchors.centerIn: parent
            width: screen.width
            height: width
            radius: width / 2
            color: "transparent"
            border.width: 2
            border.color: Qt.rgba(1, 1, 1, 0.06)
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.rgba(1, 1, 1, 0.07) }
                GradientStop { position: 0.45; color: Qt.rgba(1, 1, 1, 0.0) }
            }
            enabled: false
        }

        Item {
            id: screenMask

            width: screen.width
            height: screen.height
            layer.enabled: true
            visible: false

            Rectangle {
                anchors.fill: parent
                radius: width / 2
            }
        }
    }

    // How to use it
    Text {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 28
        text: qsTr("Wheel: turn the bezel · Drag: swipe · Crown: home · Quick settings ▸ Switch: another interface")
        color: Qt.rgba(1, 1, 1, 0.35)
        font.pixelSize: 15
    }

    // --- Watch faces ---

    // A chronograph: a deep dial, three small dials (the battery, the seconds, the date), a sweeping
    // second hand
    component ChronoFace: Item {
        id: chrono

        property bool shown: false
        readonly property real r: width / 2

        opacity: shown ? 1 : 0
        scale: shown ? 1 : 0.92
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 380; easing.type: Easing.OutCubic } }
        Behavior on scale { NumberAnimation { duration: 420; easing.type: Easing.OutCubic } }

        Rectangle {
            anchors.fill: parent
            radius: width / 2
            gradient: Gradient {
                GradientStop { position: 0; color: "#1a2a4a" }
                GradientStop { position: 1; color: "#05070d" }
            }
        }

        // The minute track
        Repeater {
            model: 60

            delegate: Item {
                required property int index

                anchors.fill: parent
                rotation: index * 6

                Rectangle {
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: chrono.r * 0.05
                    width: parent.index % 5 === 0 ? 4 : 1.5
                    height: parent.index % 5 === 0 ? chrono.r * 0.11 : chrono.r * 0.04
                    radius: 1
                    color: parent.index % 5 === 0 ? "#f4f1e8" : Qt.rgba(1, 1, 1, 0.4)
                }
            }
        }

        SubDial {
            x: chrono.r * 0.36 - width / 2
            y: chrono.r - height / 2
            value: Power.Power.hasBattery ? Power.Power.batteryPercentage / 100 : 1
            label: Power.Power.hasBattery ? Math.round(Power.Power.batteryPercentage) + "%" : "AC"
            accent: "#34c759"
        }
        SubDial {
            x: chrono.r * 1.64 - width / 2
            y: chrono.r - height / 2
            value: root.now.getSeconds() / 60
            label: String(root.now.getSeconds()).padStart(2, "0")
            accent: "#ff9f0a"
        }
        SubDial {
            x: chrono.r - width / 2
            y: chrono.r * 1.52 - height / 2
            value: root.now.getDate() / 31
            label: Qt.formatDate(root.now, "ddd d").toUpperCase()
            accent: "#5ac8fa"
        }

        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            y: chrono.r * 0.42
            text: "MAIA"
            color: "#f4f1e8"
            font.pixelSize: chrono.r * 0.09
            font.letterSpacing: chrono.r * 0.03
            font.weight: Font.Light
        }

        Hand { length: chrono.r * 0.5; thickness: chrono.r * 0.055; angle: (root.now.getHours() % 12 + root.now.getMinutes() / 60) * 30; color: "#f4f1e8"; glow: true }
        Hand { length: chrono.r * 0.78; thickness: chrono.r * 0.04; angle: (root.now.getMinutes() + root.now.getSeconds() / 60) * 6; color: "#f4f1e8"; glow: true }

        // The second hand sweeps: one smooth turn a minute, started where the second is
        Item {
            id: sweep

            anchors.fill: parent

            Rectangle {
                anchors.horizontalCenter: parent.horizontalCenter
                y: chrono.r * 0.08
                width: 2.5
                height: chrono.r * 1.08
                radius: 1
                color: "#ff5b3a"
                antialiasing: true
            }
            Rectangle {
                anchors.centerIn: parent
                width: chrono.r * 0.07
                height: width
                radius: width / 2
                color: "#ff5b3a"
            }

            RotationAnimation on rotation {
                running: chrono.shown && root.page === "face"
                from: (new Date().getSeconds() + new Date().getMilliseconds() / 1000) * 6
                to: from + 360
                duration: 60000
                loops: Animation.Infinite
            }
        }
    }

    // Three rings of the day (as a fitness watch shows them) around the time
    component RingsFace: Item {
        id: rings

        property bool shown: false
        readonly property real r: width / 2

        opacity: shown ? 1 : 0
        scale: shown ? 1 : 0.92
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 380; easing.type: Easing.OutCubic } }
        Behavior on scale { NumberAnimation { duration: 420; easing.type: Easing.OutCubic } }

        Repeater {
            model: [
                { color: "#fa114f", track: "#3d0a17", value: 0.78, radius: 0.86 },
                { color: "#92e82a", track: "#25390a", value: 0.56, radius: 0.70 },
                { color: "#1eeaef", track: "#07393a", value: 0.92, radius: 0.54 }
            ]

            delegate: Shape {
                id: ring

                required property var modelData
                property real fill: rings.shown ? modelData.value : 0

                anchors.fill: parent
                preferredRendererType: Shape.CurveRenderer
                layer.enabled: true
                layer.effect: MultiEffect { shadowEnabled: true; shadowColor: ring.modelData.color; shadowBlur: 0.6; shadowOpacity: 0.7; shadowHorizontalOffset: 0; shadowVerticalOffset: 0 }
                Behavior on fill { NumberAnimation { duration: 1200; easing.type: Easing.OutCubic } }

                ShapePath {
                    strokeColor: ring.modelData.track
                    strokeWidth: rings.r * 0.12
                    fillColor: "transparent"
                    PathAngleArc { centerX: rings.r; centerY: rings.r; radiusX: rings.r * ring.modelData.radius; radiusY: radiusX; startAngle: 0; sweepAngle: 360 }
                }
                ShapePath {
                    strokeColor: ring.modelData.color
                    strokeWidth: rings.r * 0.12
                    fillColor: "transparent"
                    capStyle: ShapePath.RoundCap
                    PathAngleArc { centerX: rings.r; centerY: rings.r; radiusX: rings.r * ring.modelData.radius; radiusY: radiusX; startAngle: -90; sweepAngle: Math.max(1, ring.fill * 360) }
                }
            }
        }

        Column {
            anchors.centerIn: parent

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: Qt.formatTime(root.now, "HH:mm")
                color: "white"
                font.pixelSize: rings.r * 0.26
                font.weight: Font.Bold
                font.features: ({ "tnum": 1 })
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: Qt.formatDate(root.now, "ddd d MMM").toUpperCase()
                color: "#92e82a"
                font.pixelSize: rings.r * 0.075
                font.weight: Font.DemiBold
            }
        }
    }

    // Light of the north drifting behind big thin digits
    component AuroraFace: Item {
        id: aurora

        property bool shown: false
        readonly property real r: width / 2

        opacity: shown ? 1 : 0
        scale: shown ? 1 : 0.92
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 380; easing.type: Easing.OutCubic } }
        Behavior on scale { NumberAnimation { duration: 420; easing.type: Easing.OutCubic } }

        Item {
            id: lights

            anchors.fill: parent
            layer.enabled: true
            layer.effect: MultiEffect { blurEnabled: true; blur: 1.0; blurMax: 64; saturation: 0.3 }

            Repeater {
                model: [
                    { color: "#7b2ff7", x: 0.25, y: 0.3, size: 0.9, period: 9000 },
                    { color: "#00d2c6", x: 0.7, y: 0.45, size: 0.8, period: 12000 },
                    { color: "#ff3d81", x: 0.45, y: 0.8, size: 0.7, period: 10500 }
                ]

                delegate: Rectangle {
                    id: blob

                    required property var modelData
                    property real phase: 0

                    width: aurora.width * modelData.size
                    height: width
                    radius: width / 2
                    color: modelData.color
                    opacity: 0.85
                    x: aurora.width * modelData.x - width / 2 + Math.sin(phase) * aurora.r * 0.25
                    y: aurora.height * modelData.y - height / 2 + Math.cos(phase * 1.3) * aurora.r * 0.2

                    NumberAnimation on phase {
                        running: aurora.shown && root.page === "face"
                        from: 0
                        to: Math.PI * 2
                        duration: blob.modelData.period
                        loops: Animation.Infinite
                    }
                }
            }
        }

        Column {
            anchors.centerIn: parent
            spacing: -aurora.r * 0.12

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: Qt.formatTime(root.now, "HH")
                color: "white"
                font.pixelSize: aurora.r * 0.62
                font.weight: Font.Thin
                font.features: ({ "tnum": 1 })
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: Qt.formatTime(root.now, "mm")
                color: Qt.rgba(1, 1, 1, 0.85)
                font.pixelSize: aurora.r * 0.62
                font.weight: Font.Thin
                font.features: ({ "tnum": 1 })
            }
        }

        // The seconds go round the edge as a point of light
        Item {
            anchors.fill: parent
            rotation: root.now.getSeconds() * 6
            Behavior on rotation { RotationAnimation { duration: 300; direction: RotationAnimation.Clockwise; easing.type: Easing.OutCubic } }

            Rectangle {
                anchors.horizontalCenter: parent.horizontalCenter
                y: aurora.r * 0.04
                width: aurora.r * 0.045
                height: width
                radius: width / 2
                color: "white"
                layer.enabled: true
                layer.effect: MultiEffect { shadowEnabled: true; shadowColor: "white"; shadowBlur: 1.0; shadowOpacity: 1 }
            }
        }
    }

    // --- Building blocks ---

    component Hand: Item {
        id: hand

        property real length
        property real thickness
        property real angle
        property color color
        property bool glow: false

        anchors.fill: parent
        rotation: angle

        Rectangle {
            anchors.horizontalCenter: parent.horizontalCenter
            y: parent.height / 2 - hand.length
            width: hand.thickness
            height: hand.length + hand.thickness
            radius: width / 2
            color: hand.color
            antialiasing: true

            // The luminous strip
            Rectangle {
                visible: hand.glow
                anchors.horizontalCenter: parent.horizontalCenter
                y: parent.height * 0.12
                width: parent.width * 0.45
                height: parent.height * 0.5
                radius: width / 2
                color: "#bff7d8"
            }
        }
    }

    component SubDial: Item {
        id: dial

        property real value: 0
        property string label
        property color accent

        width: root.screenSize * 0.22
        height: width

        Rectangle {
            anchors.fill: parent
            radius: width / 2
            color: Qt.rgba(0, 0, 0, 0.35)
            border.width: 1
            border.color: Qt.rgba(1, 1, 1, 0.15)
        }
        Shape {
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer

            ShapePath {
                strokeColor: dial.accent
                strokeWidth: dial.width * 0.07
                fillColor: "transparent"
                capStyle: ShapePath.RoundCap
                PathAngleArc {
                    centerX: dial.width / 2
                    centerY: dial.height / 2
                    radiusX: dial.width * 0.4
                    radiusY: dial.width * 0.4
                    startAngle: -90
                    sweepAngle: Math.max(1, dial.value * 360)
                }
            }
        }
        Text {
            anchors.centerIn: parent
            text: dial.label
            color: "white"
            font.pixelSize: dial.width * 0.2
            font.weight: Font.DemiBold
        }
    }

    component Toggle: Item {
        id: toggle

        property string glyph
        property string label
        property bool on: false
        property color onColor: "white"
        signal clicked()

        width: root.screenSize * 0.2
        height: width + root.screenSize * 0.06

        Rectangle {
            id: disc

            width: toggle.width
            height: width
            radius: width / 2
            color: toggle.on ? toggle.onColor : "#22262f"
            scale: toggleArea.pressed ? 0.9 : 1
            Behavior on color { ColorAnimation { duration: 200 } }
            Behavior on scale { NumberAnimation { duration: 120 } }

            Kirigami.Icon {
                anchors.centerIn: parent
                width: parent.width * 0.42
                height: width
                source: toggle.glyph
                isMask: true
                color: toggle.on ? "black" : "white"
            }
            MouseArea {
                id: toggleArea

                anchors.fill: parent
                onClicked: toggle.clicked()
            }
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: disc.bottom
            anchors.topMargin: 4
            width: toggle.width * 1.3
            horizontalAlignment: Text.AlignHCenter
            text: toggle.label
            color: Qt.rgba(1, 1, 1, 0.75)
            font.pixelSize: root.screenSize * 0.032
            elide: Text.ElideRight
        }
    }
}
