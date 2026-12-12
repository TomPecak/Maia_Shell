pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Templates as T

import LumenFrontend
import Maia.Files

// Navigation pane: Home; Places (the standard folders: Desktop, Documents…, which the user can
// hide; the menu of the section's title shows the hidden ones, dimmed, as Dolphin does); Bookmarks (the user's own folders, with their labels, in their order: KDE's places
// file, the same as Dolphin's); This PC with the home folder, the file system and the drives
// (expandable); the Recycle Bin. The current place is highlighted; the middle button opens a
// place in a new tab, the right button shows its menu.
//
// Folders dragged onto the Bookmarks are pinned where they are dropped (a line shows where); a
// bookmark dragged along them moves there. The section takes a drag of this window (FolderDrag)
// and text/uri-list of another program alike.
Item {
    id: sidebar

    required property var explorer
    readonly property var tab: explorer.currentTab
    property bool pcExpanded: true
    // The hidden standard places shown too, dimmed (each one's menu: Show in Places)
    property bool showHiddenPlaces: false
    readonly property var places: Files.places.filter(place => place.path !== Files.homePath
                                                       && (sidebar.showHiddenPlaces || !place.hidden))

    Flickable {
        id: flickable

        WheelScroller { parent: flickable; flickable: flickable }

        anchors.fill: parent
        contentHeight: column.height
        boundsBehavior: Flickable.StopAtBounds
        // The wheel and the scroll bar scroll it (a desktop pane): a press and move on a place is
        // a drag of the place
        interactive: false
        clip: true
        T.ScrollBar.vertical: LScrollBar {}

        Column {
            id: column

            width: flickable.width
            topPadding: Theme.spacingS
            bottomPadding: Theme.spacingS

            NavItem { path: "start"; label: qsTr("Home") }

            SectionHeader {
                text: qsTr("Places")
                menu: () => [{ text: qsTr("Show hidden places"), checked: sidebar.showHiddenPlaces,
                               action: () => sidebar.showHiddenPlaces = !sidebar.showHiddenPlaces }]
            }

            Repeater {
                model: sidebar.places

                delegate: NavItem {
                    required property var modelData

                    path: modelData.path
                    dimmed: modelData.hidden
                }
            }

            // The Bookmarks and where a drop lands in them
            Item {
                id: bookmarksSection

                width: parent.width
                height: bookmarksColumn.height

                Column {
                    id: bookmarksColumn

                    width: parent.width

                    SectionHeader { text: qsTr("Bookmarks") }

                    Repeater {
                        id: bookmarkItems

                        model: Files.bookmarks

                        delegate: NavItem {
                            required property var modelData

                            path: modelData.path
                            label: modelData.name
                            bookmark: modelData
                            customIcon: modelData.iconName
                        }
                    }

                    // Where the bookmarks will be, while there are none; while folders are dragged,
                    // where they go
                    Rectangle {
                        x: Theme.spacingXS
                        width: parent.width - 2 * Theme.spacingXS
                        height: visible ? hint.implicitHeight + 2 * Theme.spacingS : 0
                        visible: Files.bookmarks.length === 0
                        radius: Theme.radiusSmall
                        color: bookmarkDrop.containsDrag && bookmarkDrop.allowed ? Theme.subtleHover : "transparent"
                        border.width: sidebar.explorer.folderDrag.allFolders ? 1 : 0
                        border.color: bookmarkDrop.containsDrag && bookmarkDrop.allowed ? Theme.accent : Theme.stroke

                        Behavior on color { ColorAnimation { duration: Theme.durationFast } }

                        LText {
                            id: hint

                            x: 26 + Theme.spacingS - Theme.spacingXS
                            y: Theme.spacingS
                            width: parent.width - x - Theme.spacingS
                            text: sidebar.explorer.folderDrag.allFolders ? qsTr("Drop a folder here to pin it")
                                                                         : qsTr("Pin a folder to keep it here")
                            font.pixelSize: Theme.fontCaption
                            color: Theme.textTertiary
                            wrapMode: Text.Wrap
                            elide: Text.ElideNone
                        }
                    }
                }

                // The line where the drop lands
                Rectangle {
                    x: Theme.spacingXS + Theme.spacingS
                    width: parent.width - x - Theme.spacingXS - Theme.spacingS
                    height: 2
                    radius: 1
                    color: Theme.accent
                    y: bookmarkDrop.lineY - 1
                    opacity: bookmarkDrop.lineVisible ? 1 : 0
                    visible: opacity > 0

                    Behavior on y {
                        enabled: bookmarkDrop.lineVisible
                        NumberAnimation { duration: Theme.durationFast; easing.type: Theme.easingEnter }
                    }
                    Behavior on opacity { NumberAnimation { duration: Theme.durationFast } }
                }

                DropArea {
                    id: bookmarkDrop

                    // The drag of this window (else another program's): set when it comes in
                    property bool internal: false
                    // Only folders: this window's drag says so; another program's are local
                    // places at least (the service checks the rest)
                    property bool allowed: false
                    // Only standard places that Places shows already: nothing to pin
                    property bool inPlaces: false
                    // The bookmark the drop goes before ("" the end), and where its line is
                    property string before: ""
                    property real lineY: 0
                    // No line where a drop changes nothing (a bookmark next to its own place)
                    property bool changes: true
                    readonly property bool lineVisible: containsDrag && allowed && changes && Files.bookmarks.length > 0

                    anchors.fill: parent
                    keys: ["text/uri-list"]

                    // The gap nearest to y: before the first bookmark whose middle is below it
                    function place(y) {
                        const bookmarks = Files.bookmarks
                        let index = bookmarks.length
                        for (let i = 0; i < bookmarks.length; ++i) {
                            const item = bookmarkItems.itemAt(i)
                            if (item && item.y + item.height / 2 > y) {
                                index = i
                                break
                            }
                        }
                        before = index < bookmarks.length ? bookmarks[index].id : ""
                        const at = bookmarkItems.itemAt(Math.min(index, bookmarks.length - 1))
                        lineY = !at ? 0 : index < bookmarks.length ? at.y : at.y + at.height
                        // A bookmark dragged next to its own place stays there
                        const dragged = internal && sidebar.explorer.folderDrag.source === "bookmark"
                                        ? bookmarks.findIndex(b => b.path === sidebar.explorer.folderDrag.paths[0]) : -1
                        changes = dragged < 0 || (index !== dragged && index !== dragged + 1)
                        if (internal)
                            sidebar.explorer.folderDrag.hint = inPlaces ? qsTr("Already in Places")
                                                             : !allowed ? qsTr("Only folders can be pinned")
                                                             : !changes ? ""
                                                             : dragged >= 0 ? qsTr("Move here") : qsTr("Pin to Bookmarks")
                    }

                    onEntered: drag => {
                        internal = drag.source === sidebar.explorer.folderDrag
                        const folders = internal ? sidebar.explorer.folderDrag.allFolders : drag.hasUrls
                        const paths = internal ? sidebar.explorer.folderDrag.paths : Explorer.localPaths(drag.urls)
                        // Standard places shown in Places already need no bookmark
                        inPlaces = folders && paths.length > 0 && Explorer.pinnable(paths).length === 0
                        allowed = folders && paths.length > 0 && !inPlaces
                        if (internal)
                            sidebar.explorer.folderDrag.allowed = allowed
                        // Another program's drag that cannot land here is refused (its cursor says so)
                        if (!internal && !allowed) {
                            drag.accepted = false
                            return
                        }
                        drag.accept(Qt.LinkAction)
                        place(drag.y)
                    }
                    onPositionChanged: drag => place(drag.y)
                    onExited: {
                        if (internal) {
                            sidebar.explorer.folderDrag.hint = ""
                            sidebar.explorer.folderDrag.allowed = true
                        }
                    }
                    onDropped: drop => {
                        if (!allowed) {
                            drop.accepted = false
                            return
                        }
                        const paths = internal ? sidebar.explorer.folderDrag.paths : Explorer.localPaths(drop.urls)
                        Explorer.dropOnBookmarks(paths, before, error => {
                            if (error.length > 0)
                                sidebar.explorer.showToast(error)
                        })
                        drop.accept(Qt.LinkAction)
                    }
                }
            }

            NavDivider {}

            NavItem {
                path: "computer"
                expandable: true
                expanded: sidebar.pcExpanded
                onToggleRequested: sidebar.pcExpanded = !sidebar.pcExpanded
            }

            // Content of This PC, slides open and closed
            Item {
                width: parent.width
                height: sidebar.pcExpanded ? pcColumn.height : 0
                clip: true

                Behavior on height { NumberAnimation { duration: Theme.durationNormal; easing.type: Theme.easingStandard } }

                Column {
                    id: pcColumn

                    width: parent.width
                    opacity: sidebar.pcExpanded ? 1 : 0

                    Behavior on opacity { OpacityAnimator { duration: Theme.durationNormal } }

                    NavItem { path: Files.homePath; depth: 1; visible: path.length > 0 }
                    NavItem { path: "/"; depth: 1 }
                    Repeater {
                        model: Files.drives.map(drive => drive.mountPoint).filter(path => path !== "/")

                        delegate: NavItem {
                            required property string modelData

                            path: modelData
                            depth: 1
                        }
                    }
                }
            }

            NavItem { path: Explorer.trashLocation; visible: path.length > 0 }
        }
    }

    // --- Building blocks ---

    component NavItem: T.AbstractButton {
        id: item

        property string path
        property string label: Explorer.revision >= 0 ? Explorer.displayName(path) : ""
        property int depth: 0
        // A bookmark ({ id, name, path, iconName }), or null for the other places
        property var bookmark: null
        property string customIcon: ""
        readonly property bool pinned: bookmark !== null
        // A hidden place, shown while "Show hidden places" is on
        property bool dimmed: false
        property bool expandable: false
        property bool expanded: false
        readonly property bool current: sidebar.tab && !sidebar.tab.searching && sidebar.tab.path === path

        signal toggleRequested()

        width: parent ? parent.width : 0
        height: visible ? 32 : 0
        hoverEnabled: true
        opacity: dimmed ? 0.45 : 1
        leftInset: Theme.spacingXS
        rightInset: Theme.spacingXS
        Accessible.role: Accessible.Button
        Accessible.name: label
        onClicked: sidebar.tab.navigate(path)

        // A bookmark dragged along the Bookmarks moves there (bookmarkDrop)
        DragHandler {
            id: bookmarkDrag

            enabled: item.pinned
            target: null
            onActiveChanged: {
                const point = item.mapToItem(null, centroid.position.x, centroid.position.y)
                if (active)
                    sidebar.explorer.folderDrag.begin([{ path: item.path, name: item.label, isDir: true,
                                                         iconName: item.customIcon || "folder", genericIconName: "" }],
                                                      "bookmark", point)
                else
                    sidebar.explorer.folderDrag.finish()
            }
            onCentroidChanged: {
                if (active && sidebar.explorer.folderDrag.active)
                    sidebar.explorer.folderDrag.move(item.mapToItem(null, centroid.position.x, centroid.position.y))
            }
        }

        TapHandler {
            acceptedButtons: Qt.MiddleButton | Qt.RightButton
            onTapped: (eventPoint, button) => {
                if (button === Qt.MiddleButton) {
                    sidebar.explorer.newTab(item.path)
                } else {
                    const position = item.mapToItem(null, eventPoint.position.x, eventPoint.position.y)
                    sidebar.explorer.popupMenu(sidebar.explorer.placeMenu(item.path, item.bookmark), position.x, position.y)
                }
            }
        }

        background: Rectangle {
            radius: Theme.radiusSmall
            color: item.pressed ? Theme.subtlePressed
                 : item.current ? Theme.controlStrong
                 : item.hovered ? Theme.subtleHover
                 : "transparent"

            Behavior on color { ColorAnimation { duration: Theme.durationFast } }

            // Accent pill of the current place
            Rectangle {
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                width: 3
                height: item.current ? 16 : 0
                radius: 1.5
                color: Theme.accent

                Behavior on height { NumberAnimation { duration: Theme.durationNormal; easing.type: Theme.easingEnter } }
            }
        }

        contentItem: Item {
            // Expand / collapse arrow
            SubtleButton {
                id: chevron

                x: 4 + item.depth * 16
                anchors.verticalCenter: parent.verticalCenter
                width: 20
                height: 20
                padding: 0
                visible: item.expandable
                Accessible.name: item.expanded ? qsTr("Collapse") : qsTr("Expand")
                onClicked: item.toggleRequested()

                contentItem: Item {
                    LIcon {
                        anchors.centerIn: parent
                        iconName: "go-next-symbolic"
                        size: 10
                        tint: Theme.textSecondary
                        rotation: item.expanded ? 90 : 0

                        Behavior on rotation { RotationAnimator { duration: Theme.durationNormal; easing.type: Theme.easingStandard } }
                    }
                }
            }

            FileIcon {
                id: icon

                x: 26 + item.depth * 16
                anchors.verticalCenter: parent.verticalCenter
                iconName: item.customIcon.length > 0 && item.customIcon !== "folder" ? item.customIcon
                        : Explorer.revision >= 0 ? Explorer.folderIcon(item.path) : ""
                size: 16
            }

            LText {
                anchors.left: icon.right
                anchors.leftMargin: Theme.spacingS
                anchors.right: pin.visible ? pin.left : parent.right
                anchors.rightMargin: Theme.spacingS
                anchors.verticalCenter: parent.verticalCenter
                text: item.label
                font.weight: item.current ? Font.DemiBold : Font.Normal
            }

            LIcon {
                id: pin

                anchors.right: parent.right
                anchors.rightMargin: Theme.spacingS
                anchors.verticalCenter: parent.verticalCenter
                visible: item.pinned
                iconName: "pin-symbolic"
                size: 12
                tint: Theme.textTertiary
                opacity: item.hovered || item.current ? 1 : 0.55
            }
        }
    }

    // The title of a group of places, Fluent's way: small, dimmed, above its items; the right
    // button shows the group's menu (menu: a function giving its items)
    component SectionHeader: Item {
        id: header

        property alias text: label.text
        property var menu: null

        width: parent ? parent.width : 0
        height: 30

        LText {
            id: label

            x: Theme.spacingL
            width: parent.width - 2 * Theme.spacingL
            height: parent.height
            topPadding: Theme.spacingS
            verticalAlignment: Text.AlignVCenter
            font.pixelSize: Theme.fontCaption
            font.weight: Font.DemiBold
            color: Theme.textSecondary
        }

        TapHandler {
            acceptedButtons: Qt.RightButton
            enabled: header.menu !== null
            onTapped: eventPoint => {
                const position = header.mapToItem(null, eventPoint.position.x, eventPoint.position.y)
                sidebar.explorer.popupMenu(header.menu(), position.x, position.y)
            }
        }
    }

    component NavDivider: Item {
        width: parent ? parent.width : 0
        height: 13

        Rectangle {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: Theme.spacingL
            anchors.rightMargin: Theme.spacingL
            anchors.verticalCenter: parent.verticalCenter
            height: 1
            color: Theme.divider
        }
    }
}
