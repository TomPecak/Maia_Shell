import QtQuick

import LumenFrontend

// Entries dragged inside the window (for now onto the Bookmarks of the navigation pane): a small
// card at the pointer's tip (its corner there, the card above and right of it) with the first
// entry's icon and name, the number of the others, and a line that says what a drop does there
// (set by the place under it: "Pin to Bookmarks"); the card grows to that line smoothly.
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
        d.animateSize = false
        hint = ""
        d.shownHint = ""
        allowed = true
        d.source = source
        d.entries = entries
        move(point)
        // Last: the places under the pointer learn of it with everything above set
        d.started = true
        d.animateSize = true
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
        readonly property var first: entries.length > 0 ? entries[0] : null
        // The card's corner nearest the pointer lies this far from its tip: right of it and above,
        // so it covers neither the cursor (its arrow goes down and right) nor the place under it
        readonly property real gap: 2
        // Below the pointer (no room above): clear of the cursor's arrow
        readonly property real cursorHeight: 22
        // Kept from the window's edges; the card turns to the other side of the pointer there
        readonly property real margin: 4
        readonly property real maxWidth: 280
        // The last hint: it fades out with its text while the card shrinks
        property string shownHint: ""
        // Sizes change smoothly once the card is up; at the start it takes its size at once
        property bool animateSize: false
    }

    onHintChanged: {
        if (hint.length > 0)
            d.shownHint = hint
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

        readonly property bool hinted: folderDrag.hint.length > 0
        // As wide as its longer line, as tall as its lines
        readonly property real targetWidth: Math.min(d.maxWidth, Math.max(nameRow.implicitWidth, hinted ? hintRow.implicitWidth : 0) + 2 * Theme.spacingM)
        readonly property real targetHeight: nameRow.implicitHeight + (hinted ? Theme.spacingXS + hintRow.implicitHeight : 0) + 2 * Theme.spacingS
        // No room above or to the right: the other side of the pointer
        readonly property bool below: pointer.y - d.gap - targetHeight < d.margin
        readonly property bool toLeft: pointer.x + d.gap + targetWidth > folderDrag.width - d.margin

        // Its corner at the pointer's tip; it grows away from it
        x: toLeft ? pointer.x - d.gap - width : pointer.x + d.gap
        y: below ? pointer.y + d.cursorHeight : pointer.y - d.gap - height
        width: targetWidth
        height: targetHeight
        radius: Theme.radiusMedium
        color: Theme.surface
        border.width: 1
        border.color: Theme.stroke
        clip: true
        opacity: 0
        scale: 0.92
        transformOrigin: below ? (toLeft ? Item.TopRight : Item.TopLeft) : (toLeft ? Item.BottomRight : Item.BottomLeft)
        visible: opacity > 0

        // A longer line (the hint) widens it as the rest of the program's panels open
        Behavior on width {
            enabled: d.animateSize
            NumberAnimation { duration: Theme.durationNormal; easing.type: Theme.easingEnter }
        }
        Behavior on height {
            enabled: d.animateSize
            NumberAnimation { duration: Theme.durationNormal; easing.type: Theme.easingEnter }
        }

        Row {
            id: nameRow

            x: Theme.spacingM
            y: Theme.spacingS
            spacing: Theme.spacingS

            FileIcon {
                anchors.verticalCenter: parent.verticalCenter
                iconName: d.first ? Explorer.fileIcon(d.first.iconName, d.first.genericIconName, d.first.isDir) : ""
                size: 24
            }

            LText {
                anchors.verticalCenter: parent.verticalCenter
                width: Math.min(implicitWidth, d.maxWidth - 2 * Theme.spacingM - 24 - Theme.spacingS - (count.visible ? count.width + Theme.spacingS : 0))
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

        // What a drop does here: fades in under the name as the card grows to it
        Row {
            id: hintRow

            x: Theme.spacingM
            y: nameRow.y + nameRow.implicitHeight + Theme.spacingXS
            spacing: Theme.spacingXS
            opacity: card.hinted ? 1 : 0

            Behavior on opacity { NumberAnimation { duration: Theme.durationFast } }

            LIcon {
                anchors.verticalCenter: parent.verticalCenter
                iconName: folderDrag.allowed ? "pin-symbolic" : "action-unavailable-symbolic"
                size: 12
                tint: folderDrag.allowed ? Theme.accent : Theme.textSecondary
            }

            LText {
                anchors.verticalCenter: parent.verticalCenter
                text: d.shownHint
                font.pixelSize: Theme.fontCaption
                color: folderDrag.allowed ? Theme.textPrimary : Theme.textSecondary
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
