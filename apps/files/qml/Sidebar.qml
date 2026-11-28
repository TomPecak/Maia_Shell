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

            SectionHeader { text: qsTr("Bookmarks") }

            Repeater {
                model: Files.bookmarks

                delegate: NavItem {
                    required property var modelData

                    path: modelData.path
                    label: modelData.name
                    bookmark: modelData
                    customIcon: modelData.iconName
                }
            }

            // Where the bookmarks will be, while there are none
            LText {
                x: 26 + Theme.spacingS
                width: parent.width - x - Theme.spacingS
                height: visible ? implicitHeight + Theme.spacingS : 0
                visible: Files.bookmarks.length === 0
                text: qsTr("Pin a folder to keep it here")
                font.pixelSize: Theme.fontCaption
                color: Theme.textTertiary
                wrapMode: Text.Wrap
                elide: Text.ElideNone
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
