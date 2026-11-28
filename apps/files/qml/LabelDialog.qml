import QtQuick
import QtQuick.Layouts

import LumenFrontend

// The label of a bookmark: by default the folder's name; another one if the user wants (an
// alias, as Dolphin allows and GNOME does not). Empty gives back the folder's name.
ModalDialog {
    id: dialog

    property var bookmark: ({})
    // The window (its menus)
    property var explorer: null

    signal accepted(var bookmark, string label)

    function ask(entry) {
        bookmark = entry
        field.text = entry.name || ""
        open = true
        Qt.callLater(() => {
            field.forceActiveFocus()
            field.selectAll()
        })
    }

    function accept() {
        const folderName = (bookmark.path || "").split("/").filter(part => part.length > 0).pop() || ""
        const label = field.text.trim().length > 0 ? field.text.trim() : folderName
        close()
        if (label !== bookmark.name)
            accepted(bookmark, label)
    }

    title: qsTr("Change label")

    ColumnLayout {
        width: parent.width
        spacing: Theme.spacingS

        LText {
            Layout.fillWidth: true
            text: qsTr("The name shown in Bookmarks for %1").arg(Explorer.shortPath(dialog.bookmark.path || ""))
            color: Theme.textSecondary
            wrapMode: Text.Wrap
            elide: Text.ElideNone
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 34
            radius: Theme.radiusSmall
            color: Theme.control
            border.width: 1
            border.color: field.activeFocus ? Theme.accent : Theme.stroke

            TextInput {
                id: field

                anchors.fill: parent
                anchors.leftMargin: Theme.spacingS
                anchors.rightMargin: Theme.spacingS
                verticalAlignment: TextInput.AlignVCenter
                color: Theme.textPrimary
                selectionColor: Theme.accent
                selectedTextColor: Theme.onAccent
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontBody
                selectByMouse: true
                persistentSelection: true
                clip: true
                onAccepted: dialog.accept()

                TapHandler {
                    acceptedButtons: Qt.RightButton
                    onTapped: eventPoint => {
                        if (dialog.explorer)
                            dialog.explorer.popupTextMenu(field, eventPoint)
                    }
                }
                Keys.onEscapePressed: {
                    dialog.close()
                    dialog.dismissed()
                }
            }
        }

        LText {
            Layout.fillWidth: true
            text: qsTr("Leave it empty for the folder's name.")
            font.pixelSize: Theme.fontCaption
            color: Theme.textTertiary
        }
    }

    buttons: [
        DialogButton {
            accent: true
            text: qsTr("Save")
            onClicked: dialog.accept()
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
