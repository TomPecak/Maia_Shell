pragma ComponentBehavior: Bound

import QtQuick

import LumenFrontend
import Maia.Apps
import Maia.Files

// Details pane on the right: a large icon, the name, the type and the properties of
// the selected item, of several selected items, or of the current folder.
Item {
    id: pane

    required property var explorer
    readonly property var tab: explorer.currentTab
    readonly property var selection: tab ? tab.selectedEntries : []
    readonly property var entry: selection.length === 1 ? selection[0] : null
    readonly property bool folderInfo: selection.length === 0

    // Properties shown in the list: [{ label, value }]
    readonly property var properties: {
        if (!tab)
            return []
        if (entry) {
            const list = [{ label: qsTr("Type"), value: entry.typeName }]
            if (!entry.isDir)
                list.push({ label: qsTr("Size"), value: Explorer.formatSize(entry.size) + "  (" + Number(entry.size).toLocaleString(Qt.locale(), "f", 0) + " B)" })
            if (entry.trashId) {
                list.push({ label: qsTr("Date deleted"), value: Explorer.formatDate(entry.deleted) })
                list.push({ label: qsTr("Original location"), value: Explorer.shortPath(entry.location) })
                return list
            }
            list.push({ label: qsTr("Date modified"), value: Explorer.formatDate(entry.modified) })
            if (!entry.isDir && pane.opensWith.length > 0)
                list.push({ label: qsTr("Opens with"), value: pane.opensWith })
            list.push({ label: qsTr("MIME type"), value: entry.mimeType })
            if (entry.isSymlink)
                list.push({ label: qsTr("Link to"), value: entry.symlinkTarget })
            if (!entry.canWrite)
                list.push({ label: qsTr("Access"), value: qsTr("Read only") })
            list.push({ label: qsTr("Location"), value: Explorer.shortPath(entry.location) })
            return list
        }
        if (selection.length > 1)
            return [{ label: qsTr("Total size"), value: Explorer.formatSize(tab.selectedSize) }]
        const list = [{ label: qsTr("Location"), value: tab.isFolder ? Explorer.shortPath(tab.path) : Explorer.toLocation(tab.path) }]
        if (tab.isFolder || tab.inTrash)
            list.unshift({ label: qsTr("Items"), value: String(tab.count) })
        return list
    }

    // The default application of the selected file's type (asked from the apps service)
    property string opensWith: ""
    onEntryChanged: {
        opensWith = ""
        const file = entry
        if (!visible || !file || file.isDir || file.trashId)
            return
        Apps.appsFor(file.mimeType, (defaultApp, apps) => {
            if (pane.entry !== file)
                return
            const app = apps.find(a => a.id === defaultApp)
            pane.opensWith = app ? app.name : ""
        })
    }
    onVisibleChanged: if (visible) entryChanged()

    clip: true

    Rectangle {
        anchors.left: parent.left
        width: 1
        height: parent.height
        color: Theme.divider
    }

    Column {
        x: Theme.spacingXL
        y: Theme.spacingXL
        width: pane.width - 2 * Theme.spacingXL
        spacing: Theme.spacingM

        // Two icons: switching the source (theme / own symbolic icons) of one icon together
        // with its name would try to load the name from the wrong source for a moment
        Item {
            anchors.horizontalCenter: parent.horizontalCenter
            width: 96
            height: 96

            LIcon {
                visible: pane.selection.length <= 1
                iconName: pane.entry ? Explorer.fileIcon(pane.entry.iconName, pane.entry.genericIconName, pane.entry.isDir)
                        : pane.tab ? pane.tab.icon : "folder"
                tinted: false
                size: 96
            }

            LIcon {
                visible: pane.selection.length > 1
                iconName: "edit-select-all-symbolic"
                tint: Theme.textSecondary
                size: 96
            }
        }

        LText {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            maximumLineCount: 3
            text: pane.entry ? pane.entry.name
                : pane.selection.length > 1 ? pane.explorer.selectedCount(pane.selection.length)
                : pane.tab ? pane.tab.title : ""
            font.pixelSize: Theme.fontSubtitle - 2
            font.weight: Font.DemiBold
        }

        LText {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            visible: text.length > 0
            text: pane.entry ? pane.entry.typeName : pane.folderInfo && pane.tab && pane.tab.isFolder ? qsTr("Folder") : ""
            color: Theme.textSecondary
        }

        Rectangle {
            width: parent.width
            height: 1
            color: Theme.divider
        }

        LText {
            text: qsTr("Properties")
            font.pixelSize: Theme.fontCaption
            font.weight: Font.DemiBold
            color: Theme.textSecondary
        }

        Repeater {
            model: pane.properties

            delegate: Column {
                id: propertyRow

                required property var modelData

                width: parent ? parent.width : 0
                spacing: 2

                LText {
                    text: propertyRow.modelData.label
                    font.pixelSize: Theme.fontCaption
                    color: Theme.textTertiary
                }
                LText {
                    width: parent.width
                    text: propertyRow.modelData.value
                    wrapMode: Text.WrapAnywhere
                    maximumLineCount: 2
                }
            }
        }
    }
}
