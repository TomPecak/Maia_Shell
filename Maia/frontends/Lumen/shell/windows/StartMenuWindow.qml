import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import org.kde.layershell 1.0 as LayerShell

import LumenFrontend
import Maia.Apps

// Start menu, centered above the taskbar.
//
// Pages: "home" (pinned applications and recommended files), "all" (all applications,
// alphabetically) and search results (shown while the search field is not empty).
// Every application comes from the apps service (Maia.Apps: AppsModel for the lists; the pinned
// ones are Shell.startPins, a list of the service) and starts through it (Shell.launchApp: the
// session starts it, with the click's activation token). A right click on an application opens its
// menu, as on Windows 11: pin to Start or unpin from it, pin to the taskbar or unpin from it. The
// recommended files are a mock-up.
FlyoutWindow {
    id: startMenu

    flyoutName: "start"
    cardWidth: 640
    cardHeight: 640
    edges: LayerShell.Window.AnchorBottom

    readonly property bool searching: searchField.text.length > 0
    property string page: "home"

    onOpened: searchField.forceActiveFocus()

    onOpenChanged: {
        if (!open) {
            searchField.text = ""
            page = "home"
            appMenu.open = false
        }
    }

    // The menu of an application at a point of `item` (a right click)
    function openAppMenu(appId, item, x, y) {
        const at = item.mapToItem(appMenuLayer, x, y)
        appMenu.appId = appId
        appMenu.openUpwards = at.y + appMenu.height > appMenuLayer.height - Theme.spacingS
        appMenu.x = Math.max(Theme.spacingS, Math.min(at.x, appMenuLayer.width - appMenu.width - Theme.spacingS))
        appMenu.y = appMenu.openUpwards ? Math.max(Theme.spacingS, at.y - appMenu.height) : at.y
        appMenu.open = true
        appMenu.replay()
    }

    // All applications, by name; kept while the menu is closed, so its list keeps its rows
    AppsModel {
        id: allApps
    }

    // The matches of the search, best first (name, generic name, keywords); none without a text.
    // A key typed changes only the rows that change (the list keeps its delegates and icons).
    AppsModel {
        id: searchResults

        filter: searchField.text
        onlyMatches: true
        // The best match is selected: Enter starts it
        onFilterChanged: resultsView.currentIndex = count > 0 ? 0 : -1
    }

    // Recommended files (mock data)
    readonly property var recommended: [
        { name: "Project plan.odt", icon: "x-office-document", time: qsTr("Recently opened") },
        { name: "Holidays 2026.jpg", icon: "image-x-generic", time: qsTr("Yesterday at 18:40") },
        { name: "notes.md", icon: "text-x-generic", time: qsTr("Monday") },
        { name: "Budget.ods", icon: "x-office-spreadsheet", time: qsTr("Last week") }
    ]

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // --- Search ---

        SearchBox {
            id: searchField

            Layout.fillWidth: true
            Layout.margins: Theme.spacingXL
            Layout.bottomMargin: Theme.spacingL
            placeholderText: qsTr("Search for apps, settings and documents")

            Keys.onDownPressed: resultsView.incrementCurrentIndex()
            Keys.onUpPressed: resultsView.decrementCurrentIndex()
            Keys.onReturnPressed: resultsView.launchCurrent()
            Keys.onEnterPressed: resultsView.launchCurrent()
        }

        // --- Pages ---

        Item {
            id: pages

            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true

            // Home page: pinned applications and recommended files
            ColumnLayout {
                id: homePage

                width: pages.width
                height: pages.height
                spacing: Theme.spacingS
                x: startMenu.page === "home" ? 0 : -pages.width * 0.25
                // The page stays visible until it has faded out. NumberAnimations, not Animators:
                // an Animator drops a frame when it starts (FlyoutWindow.qml), at every switch.
                readonly property bool shown: !startMenu.searching && startMenu.page === "home"
                opacity: shown ? 1 : 0
                visible: shown || opacity > 0

                Behavior on x { NumberAnimation { duration: Theme.durationNormal; easing.type: Theme.easingEnter } }
                Behavior on opacity { NumberAnimation { duration: Theme.durationFast } }

                SectionHeader {
                    title: qsTr("Pinned")
                    actionText: qsTr("All apps")
                    onActionTriggered: startMenu.page = "all"
                }

                Grid {
                    id: pinnedGrid

                    Layout.leftMargin: Theme.spacingXL
                    Layout.rightMargin: Theme.spacingXL
                    columns: 6

                    // A tile dropped elsewhere slides there
                    move: Transition {
                        NumberAnimation { properties: "x,y"; duration: Theme.durationNormal; easing.type: Theme.easingEnter }
                    }

                    Repeater {
                        model: Shell.startPins

                        // Roles through 'model': the 'icon' role would clash with AbstractButton.icon
                        delegate: AppTile {
                            id: tile

                            required property var model

                            objectName: "pinned:" + model.id
                            text: model.name
                            iconSource: Theme.iconUrl(model.icon)
                            onClicked: Shell.launchApp(model.id, startMenu)

                            z: tileHandler.active ? 1 : 0
                            opacity: tileHandler.active ? 0.8 : 1
                            transform: Translate {
                                x: tileHandler.active ? tileHandler.activeTranslation.x : 0
                                y: tileHandler.active ? tileHandler.activeTranslation.y : 0
                            }

                            TapHandler {
                                acceptedButtons: Qt.RightButton
                                onTapped: eventPoint => startMenu.openAppMenu(tile.model.id, tile, eventPoint.position.x, eventPoint.position.y)
                            }

                            // Dragged to another place among the pinned
                            DragHandler {
                                id: tileHandler

                                target: null
                                onActiveChanged: {
                                    if (active) {
                                        tileDrag.tile = tile
                                        tileDrag.point = Qt.point(tile.x + tile.width / 2, tile.y + tile.height / 2)
                                        return
                                    }
                                    const landing = tileDrag.target
                                    tileDrag.tile = null
                                    if (landing)
                                        Shell.startPins.pin(tile.model.id, landing.before)
                                }
                                onActiveTranslationChanged: {
                                    if (active)
                                        tileDrag.point = Qt.point(tile.x + tile.width / 2 + activeTranslation.x,
                                                                  tile.y + tile.height / 2 + activeTranslation.y)
                                }
                            }
                        }
                    }
                }

                // Dragging a pinned tile: where it lands is before the tile under the pointer (its
                // left half) or after it (its right half), in the order of the list
                QtObject {
                    id: tileDrag

                    property Item tile: null
                    property point point: Qt.point(0, 0)
                    readonly property var target: {
                        if (!tile)
                            return null
                        const tiles = Array.prototype.filter.call(pinnedGrid.children, t => t !== tile && t.objectName.startsWith("pinned:"))
                        const over = tiles.find(t => point.y >= t.y && point.y < t.y + t.height && point.x < t.x + t.width)
                                     || tiles.find(t => point.y < t.y + t.height)
                        if (!over || point.y >= over.y + over.height)
                            return { before: "", x: tiles.length ? tiles[tiles.length - 1].x + tiles[tiles.length - 1].width : 0,
                                     y: tiles.length ? tiles[tiles.length - 1].y : 0 }
                        const after = point.x > over.x + over.width / 2
                        const index = tiles.indexOf(over) + (after ? 1 : 0)
                        const next = tiles[index]
                        return { before: next ? next.model.id : "", x: after ? over.x + over.width : over.x, y: over.y }
                    }
                }

                LText {
                    Layout.leftMargin: Theme.spacingXL + Theme.spacingS
                    visible: Shell.startPins.count === 0
                    text: qsTr("Pin apps here from All apps: right-click an app")
                    color: Theme.textSecondary
                }

                SectionHeader {
                    Layout.topMargin: Theme.spacingL
                    title: qsTr("Recommended")
                    actionText: qsTr("More")
                }

                Grid {
                    Layout.leftMargin: Theme.spacingXL
                    Layout.rightMargin: Theme.spacingXL
                    columns: 2
                    columnSpacing: Theme.spacingS

                    Repeater {
                        model: startMenu.recommended

                        delegate: ListButton {
                            required property var modelData

                            width: (pages.width - 2 * Theme.spacingXL - Theme.spacingS) / 2
                            text: modelData.name
                            subtitle: modelData.time
                            iconSource: Theme.iconUrl(modelData.icon)
                        }
                    }
                }

                Item { Layout.fillHeight: true }
            }

            // All applications page
            ColumnLayout {
                id: allAppsPage

                width: pages.width
                height: pages.height
                spacing: Theme.spacingS
                x: startMenu.page === "all" ? 0 : pages.width * 0.25
                readonly property bool shown: !startMenu.searching && startMenu.page === "all"
                opacity: shown ? 1 : 0
                visible: shown || opacity > 0

                Behavior on x { NumberAnimation { duration: Theme.durationNormal; easing.type: Theme.easingEnter } }
                Behavior on opacity { NumberAnimation { duration: Theme.durationFast } }

                SectionHeader {
                    title: qsTr("All apps")
                    actionText: qsTr("Back")
                    onActionTriggered: startMenu.page = "home"
                }

                AppListView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    model: allApps
                }
            }

            // Search results
            ColumnLayout {
                width: pages.width
                height: pages.height
                spacing: Theme.spacingS
                opacity: startMenu.searching ? 1 : 0
                visible: startMenu.searching || opacity > 0

                Behavior on opacity { NumberAnimation { duration: Theme.durationFast } }

                SectionHeader {
                    title: resultsView.count > 0 ? qsTr("Best matches") : qsTr("No results")
                }

                AppListView {
                    id: resultsView

                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    model: searchResults
                    highlightCurrent: true
                }
            }
        }

        // --- Footer: user and power ---

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 64
            color: Theme.card
            bottomLeftRadius: Theme.radiusLarge
            bottomRightRadius: Theme.radiusLarge

            Rectangle {
                width: parent.width
                height: 1
                color: Theme.divider
            }

            SubtleButton {
                anchors.left: parent.left
                anchors.leftMargin: Theme.spacingXL
                anchors.verticalCenter: parent.verticalCenter
                height: 40
                Accessible.name: Shell.userName

                contentItem: Row {
                    spacing: Theme.spacingM

                    Rectangle {
                        width: 32
                        height: 32
                        radius: 16
                        color: Theme.accent

                        LText {
                            anchors.centerIn: parent
                            text: Shell.userInitials
                            color: Theme.onAccent
                            font.weight: Font.DemiBold
                        }
                    }

                    LText {
                        anchors.verticalCenter: parent.verticalCenter
                        text: Shell.userName
                    }
                }
            }

            SubtleButton {
                id: powerButton

                anchors.right: parent.right
                anchors.rightMargin: Theme.spacingXL
                anchors.verticalCenter: parent.verticalCenter
                width: 40
                height: 40
                highlighted: powerMenu.visible
                Accessible.name: qsTr("Power")
                onClicked: powerMenu.visible ? powerMenu.close() : powerMenu.open()

                contentItem: Item {
                    LIcon { anchors.centerIn: parent; iconName: "system-shutdown-symbolic" }
                }

                PowerMenu {
                    id: powerMenu

                    x: powerButton.width - width
                    y: -height - Theme.spacingS
                }
            }
        }
    }

    // The mark of the place a dragged pinned tile lands in (over the card: in the grid it would
    // be a cell of it)
    Rectangle {
        readonly property point at: tileDrag.target ? pinnedGrid.mapToItem(parent, tileDrag.target.x, tileDrag.target.y)
                                                   : Qt.point(0, 0)
        visible: tileDrag.target !== null
        x: at.x - width / 2
        y: at.y + Theme.spacingS
        width: 2
        height: 68
        radius: 1
        color: Theme.accent
        z: 5
    }

    // --- The menu of an application ---

    // Over the whole card: a click outside the menu closes it
    MouseArea {
        id: appMenuLayer

        width: startMenu.cardWidth
        height: startMenu.cardHeight
        z: 10
        enabled: appMenu.open
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        onPressed: appMenu.open = false

        LMenu {
            id: appMenu

            objectName: "startAppMenu"
            property string appId
            readonly property bool onStart: Shell.startPins.ids.includes(appId)
            readonly property bool onTaskbar: Shell.taskbarPins.ids.includes(appId)

            implicitWidth: 220

            LMenuItem {
                objectName: "startPinItem"
                text: appMenu.onStart ? qsTr("Unpin from Start") : qsTr("Pin to Start")
                iconName: appMenu.onStart ? "window-unpin-symbolic" : "pin-symbolic"
                onClicked: {
                    Shell.togglePin(Shell.startPins, appMenu.appId)
                    appMenu.open = false
                }
            }
            LMenuItem {
                objectName: "taskbarPinItem"
                text: appMenu.onTaskbar ? qsTr("Unpin from taskbar") : qsTr("Pin to taskbar")
                iconName: appMenu.onTaskbar ? "window-unpin-symbolic" : "pin-symbolic"
                onClicked: {
                    Shell.togglePin(Shell.taskbarPins, appMenu.appId)
                    appMenu.open = false
                }
            }
        }
    }

    // --- Local components ---

    // Section title with an optional action button on the right
    component SectionHeader: RowLayout {
        id: header

        property string title
        property string actionText
        signal actionTriggered()

        Layout.fillWidth: true
        Layout.leftMargin: Theme.spacingXL + Theme.spacingS
        Layout.rightMargin: Theme.spacingXL

        LText {
            Layout.fillWidth: true
            text: header.title
            font.weight: Font.DemiBold
        }

        SubtleButton {
            visible: header.actionText.length > 0
            leftPadding: Theme.spacingM
            rightPadding: Theme.spacingM
            onClicked: header.actionTriggered()
            background: Rectangle {
                radius: Theme.radiusSmall
                color: parent.pressed ? Theme.subtlePressed : parent.hovered ? Theme.controlStrong : Theme.control
                border.width: 1
                border.color: Theme.stroke
            }
            contentItem: Row {
                spacing: Theme.spacingXS
                LText { text: header.actionText; font.pixelSize: Theme.fontCaption }
                LIcon { anchors.verticalCenter: parent.verticalCenter; size: 10; iconName: "go-next-symbolic" }
            }
        }
    }

    // Row with an icon, a title and an optional subtitle
    component ListButton: SubtleButton {
        id: listButton

        property url iconSource
        property string subtitle

        height: subtitle.length > 0 ? 56 : 44
        padding: Theme.spacingS
        leftPadding: Theme.spacingM

        contentItem: RowLayout {
            spacing: Theme.spacingM

            Image {
                Layout.preferredWidth: 28
                Layout.preferredHeight: 28
                sourceSize: Qt.size(28, 28)
                source: listButton.iconSource
                asynchronous: true
            }

            Column {
                Layout.fillWidth: true

                LText {
                    width: parent.width
                    text: listButton.text
                }
                LText {
                    width: parent.width
                    text: listButton.subtitle
                    visible: listButton.subtitle.length > 0
                    font.pixelSize: Theme.fontCaption
                    color: Theme.textSecondary
                }
            }
        }
    }

    // List of applications of an AppsModel (roles: id, name, icon)
    component AppListView: ListView {
        id: list

        property bool highlightCurrent: false

        function launchCurrent() {
            if (currentItem)
                Shell.launchApp(currentItem.appId, startMenu)
        }

        leftMargin: Theme.spacingXL
        rightMargin: Theme.spacingXL
        spacing: 2
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        keyNavigationEnabled: false
        // Scrolling hands the rows that leave to the ones that come (no delegate built per row),
        // and a screen of rows below is ready before it is scrolled to
        reuseItems: true
        cacheBuffer: Math.max(0, height)

        // Roles are read through 'model', the 'icon' role would clash with AbstractButton.icon
        delegate: ListButton {
            required property var model
            readonly property string appId: model.id

            width: list.width - list.leftMargin - list.rightMargin
            text: model.name
            iconSource: Theme.iconUrl(model.icon)
            highlighted: list.highlightCurrent && ListView.isCurrentItem
            onClicked: Shell.launchApp(appId, startMenu)

            TapHandler {
                acceptedButtons: Qt.RightButton
                onTapped: eventPoint => startMenu.openAppMenu(parent.appId, parent, eventPoint.position.x, eventPoint.position.y)
            }
        }

        // Thin scroll indicator on the right
        Rectangle {
            anchors.right: parent.right
            anchors.rightMargin: Theme.spacingS
            y: list.visibleArea.yPosition * list.height
            width: 3
            height: list.visibleArea.heightRatio * list.height
            radius: 1.5
            color: Theme.textTertiary
            visible: list.visibleArea.heightRatio < 1
            opacity: list.moving ? 0.8 : 0.3

            Behavior on opacity { NumberAnimation { duration: Theme.durationNormal } }
        }
    }

    // Power menu: signing out, then the power actions the system offers (Shell.powerAction)
    component PowerMenu: T.Popup {
        id: menu

        padding: Theme.spacingXS
        implicitWidth: 200
        implicitHeight: menuColumn.implicitHeight + topPadding + bottomPadding

        enter: Transition {
            ParallelAnimation {
                NumberAnimation { property: "opacity"; from: 0; to: 1; duration: Theme.durationNormal; easing.type: Theme.easingEnter }
                NumberAnimation { property: "scale"; from: 0.95; to: 1; duration: Theme.durationNormal; easing.type: Theme.easingEnter }
            }
        }
        exit: Transition {
            NumberAnimation { property: "opacity"; to: 0; duration: Theme.durationFast; easing.type: Theme.easingExit }
        }

        background: Rectangle {
            radius: Theme.radiusMedium
            color: Theme.surface
            border.width: 1
            border.color: Theme.stroke
        }

        contentItem: Column {
            id: menuColumn

            Repeater {
                // Actions the system does not offer are left out, not shown disabled
                model: [
                    { text: qsTr("Sign out"), icon: "system-log-out-symbolic", action: "logout", available: true, separatorAfter: true },
                    { text: qsTr("Sleep"), icon: "system-suspend-symbolic", action: "suspend", available: Shell.canSuspend },
                    { text: qsTr("Restart"), icon: "system-reboot-symbolic", action: "reboot", available: Shell.canReboot },
                    { text: qsTr("Shut down"), icon: "system-shutdown-symbolic", action: "shutdown", available: Shell.canPowerOff }
                ].filter(entry => entry.available)

                delegate: Column {
                    required property var modelData

                    width: menu.availableWidth

                    SubtleButton {
                        width: parent.width
                        height: 36
                        leftPadding: Theme.spacingM
                        Accessible.name: modelData.text
                        onClicked: {
                            menu.close()
                            Shell.powerAction(modelData.action)
                        }

                        contentItem: Row {
                            spacing: Theme.spacingM
                            LIcon { anchors.verticalCenter: parent.verticalCenter; iconName: modelData.icon }
                            LText { anchors.verticalCenter: parent.verticalCenter; text: modelData.text }
                        }
                    }

                    // Separates ending the session from the power actions
                    Item {
                        visible: modelData.separatorAfter === true
                        width: parent.width
                        height: Theme.spacingS + 1

                        Rectangle {
                            anchors.centerIn: parent
                            width: parent.width - 2 * Theme.spacingS
                            height: 1
                            color: Theme.stroke
                        }
                    }
                }
            }
        }
    }
}
