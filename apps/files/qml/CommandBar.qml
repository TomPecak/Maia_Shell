import QtQuick
import QtQuick.Layouts

import LumenFrontend
import Maia.Files

// Command bar: New, the clipboard and file commands, Sort, View, more commands and
// the details pane. The commands are enabled by the selection and the folder.
Item {
    id: commands

    required property var explorer
    readonly property var tab: explorer.currentTab
    readonly property bool hasSelection: tab ? tab.selectedCount > 0 : false
    readonly property bool canModify: tab ? tab.canModify : false
    readonly property bool inTrash: tab ? tab.inTrash : false

    implicitHeight: 44

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: Theme.spacingM
        anchors.rightMargin: Theme.spacingM
        spacing: 2

        ExplorerButton {
            iconName: "list-add-symbolic"
            text: qsTr("New")
            dropdown: true
            enabled: commands.canModify
            onClicked: commands.explorer.popupMenuBelow(commands.explorer.newMenu(), this)
        }

        Divider {}

        ExplorerButton {
            iconName: "edit-cut-symbolic"
            toolTip: qsTr("Cut (Ctrl+X)")
            visible: !commands.inTrash
            enabled: commands.hasSelection && commands.canModify
            onClicked: commands.explorer.copySelection(true)
        }
        ExplorerButton {
            iconName: "edit-copy-symbolic"
            toolTip: qsTr("Copy (Ctrl+C)")
            visible: !commands.inTrash
            enabled: commands.hasSelection
            onClicked: commands.explorer.copySelection(false)
        }
        ExplorerButton {
            iconName: "edit-paste-symbolic"
            toolTip: qsTr("Paste (Ctrl+V)")
            visible: !commands.inTrash
            enabled: commands.explorer.canPaste
            onClicked: commands.explorer.paste()
        }
        ExplorerButton {
            iconName: "edit-rename-symbolic"
            toolTip: qsTr("Rename (F2)")
            visible: !commands.inTrash
            enabled: commands.tab !== null && commands.tab.selectedCount === 1 && commands.canModify
            onClicked: commands.explorer.renameSelection()
        }
        ExplorerButton {
            iconName: "edit-delete-symbolic"
            toolTip: commands.inTrash ? qsTr("Delete permanently (Delete)") : qsTr("Move to the Recycle Bin (Delete)")
            enabled: commands.hasSelection && (commands.canModify || commands.inTrash)
            onClicked: commands.explorer.deleteSelection()
        }

        // In the Recycle Bin: back where they came from, or all of it gone
        ExplorerButton {
            visible: commands.inTrash
            iconName: "edit-undo-symbolic"
            text: qsTr("Restore")
            enabled: commands.hasSelection
            onClicked: commands.explorer.restoreSelection()
        }
        ExplorerButton {
            visible: commands.inTrash
            iconName: "trash-empty-symbolic"
            text: qsTr("Empty Recycle Bin")
            enabled: commands.tab !== null && commands.tab.count > 0
            onClicked: commands.explorer.emptyTrash()
        }

        Divider {}

        ExplorerButton {
            iconName: "view-sort-symbolic"
            text: qsTr("Sort")
            dropdown: true
            onClicked: commands.explorer.popupMenuBelow(commands.explorer.sortMenu(), this)
        }
        ExplorerButton {
            iconName: commands.tab && commands.tab.viewMode === "details" ? "view-list-details-symbolic" : "view-list-icons-symbolic"
            text: qsTr("View")
            dropdown: true
            onClicked: commands.explorer.popupMenuBelow(commands.explorer.viewMenu(), this)
        }

        ExplorerButton {
            iconName: "view-more-horizontal-symbolic"
            toolTip: qsTr("See more")
            onClicked: commands.explorer.popupMenuBelow(commands.explorer.moreMenu(), this)
        }

        Item { Layout.fillWidth: true }

        ExplorerButton {
            iconName: "view-right-new-symbolic"
            text: qsTr("Details")
            highlighted: commands.explorer.detailsPaneVisible
            toolTip: qsTr("Show the details pane (Alt+Shift+P)")
            onClicked: commands.explorer.detailsPaneVisible = !commands.explorer.detailsPaneVisible
        }
    }

    component Divider: Rectangle {
        Layout.preferredWidth: 1
        Layout.preferredHeight: 20
        Layout.leftMargin: Theme.spacingXS
        Layout.rightMargin: Theme.spacingXS
        color: Theme.divider
    }
}
