import QtQuick

import LumenFrontend

// Entries dragged inside the window (for now onto the Bookmarks of the navigation pane): a small
// card under the pointer with the first entry's icon and name, the number of the others, and a line
// that says what a drop does there (set by the place under it: "Pin to Bookmarks").
//
// An internal drag (Drag.Internal: no nested event loop of a system drag, the window keeps
// drawing). The places that take entries (DropArea) know it by drag.source and read `paths`; it
// carries text/uri-list too, so the same places can take a system drag from another program, and
// this one can become a system drag later without changing them.
Item {
    id: folderDrag

    // The entries ({ path, name, isDir, iconName, genericIconName }): where they come from
    // ("entries": a folder's view; "bookmark": the Bookmarks themselves)
    readonly property bool active: d.started
    readonly property var paths: d.entries.map(entry => entry.path)
    readonly property bool allFolders: d.entries.length > 0 && d.entries.every(entry => entry.isDir)
    readonly property string source: d.source
    // What a drop does where the pointer is ("" nothing); `allowed` false: it cannot be dropped there
    property string hint: ""
    property bool allowed: true

    // Starts at the point of the window where the pointer is
    function begin(entries, source, point) {
        if (!entries || entries.length === 0)
            return
        hint = ""
        allowed = true
        d.source = source
        d.entries = entries
        move(point)
        // Last: the places under the pointer learn of it with everything above set
        d.started = true
        appear.restart()
    }

    function move(point) {
        pointer.x = point.x
        pointer.y = point.y
    }

    // Drops where the pointer is; true when a place took it
    function finish() {
        if (!active)
            return false
        const taken = pointer.Drag.drop() !== Qt.IgnoreAction
        end()
        return taken
    }

    function cancel() {
        if (active) {
            pointer.Drag.cancel()
            end()
        }
    }

    function end() {
        d.started = false
        d.entries = []
        hint = ""
        appear.stop()
        vanish.restart()
    }

    anchors.fill: parent
    z: 85

    QtObject {
        id: d

        property var entries: []
        property string source: ""
        property bool started: false
        // The card lies below and right of the pointer, as a cursor's label
        readonly property point offset: Qt.point(14, 18)
        readonly property var first: entries.length > 0 ? entries[0] : null
    }

    // The point that drops: the pointer itself (the places under it get the drag)
    Item {
        id: pointer

        width: 1
        height: 1

        Drag.active: folderDrag.active
        Drag.dragType: Drag.Internal
        Drag.source: folderDrag
        Drag.keys: ["text/uri-list"]
        Drag.mimeData: ({ "text/uri-list": Explorer.uriList(folderDrag.paths) })
        Drag.supportedActions: Qt.LinkAction
        Drag.proposedAction: Qt.LinkAction
    }

    Rectangle {
        id: card

        x: pointer.x + d.offset.x
        y: pointer.y + d.offset.y
        width: Math.min(280, row.implicitWidth + 2 * Theme.spacingM)
        height: column.implicitHeight + 2 * Theme.spacingS
        radius: Theme.radiusMedium
        color: Theme.surface
        border.width: 1
        border.color: Theme.stroke
        opacity: 0
        scale: 0.92
        transformOrigin: Item.TopLeft
        visible: opacity > 0


        Column {
            id: column

            x: Theme.spacingM
            y: Theme.spacingS
            width: card.width - 2 * Theme.spacingM
            spacing: Theme.spacingXS

            Row {
                id: row

                spacing: Theme.spacingS

                FileIcon {
                    anchors.verticalCenter: parent.verticalCenter
                    iconName: d.first ? Explorer.fileIcon(d.first.iconName, d.first.genericIconName, d.first.isDir) : ""
                    size: 24
                }

                LText {
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.min(implicitWidth, 280 - 2 * Theme.spacingM - 24 - Theme.spacingS - (count.visible ? count.width + Theme.spacingS : 0))
                    text: d.first ? d.first.name : ""
                }

                // The others dragged with it
                Rectangle {
                    id: count

                    anchors.verticalCenter: parent.verticalCenter
                    visible: d.entries.length > 1
                    width: Math.max(height, countText.implicitWidth + Theme.spacingS)
                    height: 18
                    radius: height / 2
                    color: Theme.accent

                    LText {
                        id: countText

                        anchors.centerIn: parent
                        text: "+" + (d.entries.length - 1)
                        font.pixelSize: Theme.fontCaption
                        font.weight: Font.DemiBold
                        color: "white"
                    }
                }
            }

            // What a drop does here
            Row {
                visible: folderDrag.hint.length > 0
                spacing: Theme.spacingXS

                LIcon {
                    anchors.verticalCenter: parent.verticalCenter
                    iconName: folderDrag.allowed ? "pin-symbolic" : "action-unavailable-symbolic"
                    size: 12
                    tint: folderDrag.allowed ? Theme.accent : Theme.textSecondary
                }

                LText {
                    anchors.verticalCenter: parent.verticalCenter
                    text: folderDrag.hint
                    font.pixelSize: Theme.fontCaption
                    color: folderDrag.allowed ? Theme.textPrimary : Theme.textSecondary
                }
            }
        }
    }

    // Comes up under the pointer; goes at a drop or a cancel
    ParallelAnimation {
        id: appear

        NumberAnimation { target: card; property: "opacity"; to: 0.96; duration: Theme.durationFast; easing.type: Theme.easingEnter }
        NumberAnimation { target: card; property: "scale"; to: 1; duration: Theme.durationFast; easing.type: Theme.easingEnter }
    }

    ParallelAnimation {
        id: vanish

        NumberAnimation { target: card; property: "opacity"; to: 0; duration: Theme.durationFast; easing.type: Theme.easingExit }
        NumberAnimation { target: card; property: "scale"; to: 0.92; duration: Theme.durationFast; easing.type: Theme.easingExit }
    }
}
