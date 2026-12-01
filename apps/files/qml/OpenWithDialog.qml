pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

import LumenFrontend
import Maia.Apps

// "How do you want to open this file?": the applications that say they open the type first,
// then every other one, a search, and "Always use this app" (the user's default for the type,
// in mimeapps.list through the apps service).
ModalDialog {
    id: dialog

    property var entry: ({})
    property Window window: null
    property string chosen: ""

    signal failed(string message)
    // The chosen application starts with the file (the window shows it is being opened)
    signal launching(var entry, string appName)

    // Opens the dialog for the entry; reason: why the default did not open it ("" none)
    function ask(file, reason) {
        entry = file
        message.text = reason
        search.text = ""
        always.checked = false
        apps.mimeType = file.mimeType || ""
        chosen = apps.count > 0 ? apps.get(0).id : ""
        open = true
        Qt.callLater(() => search.forceActiveFocus())
    }

    function openChosen() {
        if (chosen.length === 0)
            return
        const app = chosen
        const file = entry
        const remember = always.checked
        close()
        if (remember)
            Apps.setDefault(file.mimeType, app, error => { if (error.length > 0) dialog.failed(error) })
        dialog.launching(file, Apps.app(app).name || "")
        Apps.launch(app, [file.path], dialog.window, error => { if (error.length > 0) dialog.failed(error) })
    }

    cardWidth: 460
    title: qsTr("How do you want to open “%1”?").arg(entry.name || "")

    AppsModel {
        id: apps

        filter: search.text
    }

    ColumnLayout {
        width: parent.width
        spacing: Theme.spacingS

        LText {
            id: message

            Layout.fillWidth: true
            visible: text.length > 0
            color: Theme.critical
            wrapMode: Text.Wrap
            elide: Text.ElideNone
        }

        SearchBox {
            id: search

            Layout.fillWidth: true
            placeholderText: qsTr("Search for an app")
            Keys.onDownPressed: list.incrementCurrentIndex()
            Keys.onUpPressed: list.decrementCurrentIndex()
            Keys.onReturnPressed: dialog.openChosen()
            Keys.onEnterPressed: dialog.openChosen()
        }

        ListView {
            id: list

            Layout.fillWidth: true
            Layout.preferredHeight: 280
            clip: true
            model: apps
            currentIndex: 0
            boundsBehavior: Flickable.StopAtBounds
            onCurrentIndexChanged: {
                const app = apps.get(currentIndex)
                if (app.id)
                    dialog.chosen = app.id
            }
            onCountChanged: {
                currentIndex = 0
                const app = apps.get(0)
                dialog.chosen = app.id || ""
            }

            delegate: Rectangle {
                id: row

                required property int index
                required property string id
                required property string name
                required property string genericName
                required property string icon
                required property bool opensType

                width: ListView.view.width
                height: 44
                radius: Theme.radiusSmall
                color: dialog.chosen === id ? Theme.selection : rowHover.hovered ? Theme.subtleHover : "transparent"

                HoverHandler { id: rowHover }

                TapHandler {
                    onTapped: {
                        list.currentIndex = row.index
                        dialog.chosen = row.id
                    }
                    onDoubleTapped: dialog.openChosen()
                }

                FileIcon {
                    id: appIcon

                    anchors.left: parent.left
                    anchors.leftMargin: Theme.spacingS
                    anchors.verticalCenter: parent.verticalCenter
                    size: 28
                    iconName: row.icon.length > 0 ? row.icon : "application-x-executable"
                }

                Column {
                    anchors.left: appIcon.right
                    anchors.leftMargin: Theme.spacingM
                    anchors.right: parent.right
                    anchors.rightMargin: Theme.spacingS
                    anchors.verticalCenter: parent.verticalCenter

                    LText {
                        width: parent.width
                        text: row.name
                    }

                    LText {
                        width: parent.width
                        visible: text.length > 0
                        text: row.opensType ? (row.genericName.length > 0 ? row.genericName : qsTr("Opens this type"))
                                            : row.genericName
                        font.pixelSize: Theme.fontCaption
                        color: Theme.textSecondary
                    }
                }
            }
        }

        Item {
            Layout.fillWidth: true
            implicitHeight: 28
            visible: (dialog.entry.mimeType || "").length > 0

            Rectangle {
                id: box

                anchors.verticalCenter: parent.verticalCenter
                width: 18
                height: 18
                radius: Theme.radiusSmall
                color: always.checked ? Theme.accent : "transparent"
                border.width: always.checked ? 0 : 1
                border.color: Theme.textSecondary

                LIcon {
                    anchors.centerIn: parent
                    iconName: "checkmark-symbolic"
                    size: 12
                    tint: Theme.onAccent
                    visible: always.checked
                }
            }

            LText {
                anchors.left: box.right
                anchors.leftMargin: Theme.spacingS
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                text: qsTr("Always use this app for %1").arg(dialog.entry.typeName || dialog.entry.mimeType || "")
            }

            MouseArea {
                id: always

                property bool checked: false

                anchors.fill: parent
                cursorShape: Qt.PointingHandCursor
                onClicked: checked = !checked
            }
        }
    }

    buttons: [
        DialogButton {
            accent: true
            text: qsTr("Open")
            enabled: dialog.chosen.length > 0
            onClicked: dialog.openChosen()
        },
        DialogButton {
            text: qsTr("Cancel")
            onClicked: {
                dialog.close()
                dialog.dismissed()
            }
        }
    ]
}
