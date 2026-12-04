pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

import LumenFrontend
import Maia.SettingsKit
import Maia.Apps
import Maia.Autostart

// "Add a startup app": the installed apps (Maia.Apps), a search above them with the focus in it,
// so typing a few letters and Enter is enough. An app that starts already is marked and cannot be
// chosen again; one that is in the list but turned off is turned on by adding it.
ContentDialog {
    id: dialog

    property string chosen: ""

    function ask() {
        search.text = ""
        chooseFirst()
        open()
        Qt.callLater(() => search.forceActiveFocus())
    }

    function startsAlready(id) {
        return Autostart.enabledIds.indexOf(id) >= 0
    }

    // The first one that can be chosen (the best match of the search)
    function chooseFirst() {
        for (let row = 0; row < apps.count; ++row) {
            const id = apps.get(row).id
            if (!startsAlready(id)) {
                list.currentIndex = row
                chosen = id
                return
            }
        }
        chosen = ""
    }

    function add() {
        if (chosen.length === 0 || busy)
            return
        busy = true
        Autostart.addApplication(chosen, (error, id) => {
            dialog.busy = false
            if (error.length > 0) {
                dialog.error = error
                return
            }
            dialog.close()
        })
    }

    title: qsTr("Add a startup app")
    primaryText: qsTr("Add")
    primaryEnabled: chosen.length > 0
    onAccepted: add()

    AppsModel {
        id: apps

        filter: search.text
    }

    SearchBox {
        id: search

        objectName: "search"
        Layout.fillWidth: true
        placeholderText: qsTr("Search for an app")
        onTextChanged: Qt.callLater(dialog.chooseFirst)
        Keys.onDownPressed: list.incrementCurrentIndex()
        Keys.onUpPressed: list.decrementCurrentIndex()
        Keys.onReturnPressed: dialog.add()
        Keys.onEnterPressed: dialog.add()
    }

    LText {
        visible: !Apps.connected
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        color: Theme.textSecondary
        text: qsTr("The apps service (maia-apps-service) is not running.")
    }

    ListView {
        id: list

        objectName: "apps"
        Layout.fillWidth: true
        Layout.preferredHeight: 320
        clip: true
        model: apps
        boundsBehavior: Flickable.StopAtBounds
        onCurrentIndexChanged: {
            const app = apps.get(currentIndex)
            if (app.id && !dialog.startsAlready(app.id))
                dialog.chosen = app.id
        }

        delegate: Rectangle {
            id: row

            required property int index
            required property string id
            required property string name
            required property string genericName
            required property string icon
            readonly property bool added: dialog.startsAlready(id)

            width: ListView.view.width
            height: 44
            radius: Theme.radiusSmall
            color: dialog.chosen === id ? Theme.selection : rowHover.hovered && !added ? Theme.subtleHover : "transparent"

            HoverHandler { id: rowHover }

            TapHandler {
                enabled: !row.added
                onTapped: {
                    list.currentIndex = row.index
                    dialog.chosen = row.id
                }
                onDoubleTapped: dialog.add()
            }

            LIcon {
                id: appIcon

                anchors.left: parent.left
                anchors.leftMargin: Theme.spacingS
                anchors.verticalCenter: parent.verticalCenter
                iconName: row.icon.length > 0 ? row.icon : "application-x-executable"
                tinted: false
                size: 28
                opacity: row.added ? 0.5 : 1
            }

            Column {
                anchors.left: appIcon.right
                anchors.leftMargin: Theme.spacingM
                anchors.right: addedMark.visible ? addedMark.left : parent.right
                anchors.rightMargin: Theme.spacingS
                anchors.verticalCenter: parent.verticalCenter
                opacity: row.added ? 0.5 : 1

                LText {
                    width: parent.width
                    text: row.name
                }

                LText {
                    width: parent.width
                    visible: text.length > 0
                    text: row.added ? qsTr("Starts already") : row.genericName
                    font.pixelSize: Theme.fontCaption
                    color: Theme.textSecondary
                }
            }

            LIcon {
                id: addedMark

                visible: row.added
                anchors.right: parent.right
                anchors.rightMargin: Theme.spacingM
                anchors.verticalCenter: parent.verticalCenter
                iconName: "checkmark-symbolic"
                size: 16
            }
        }
    }
}
