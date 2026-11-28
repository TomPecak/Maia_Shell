import QtQuick

import LumenFrontend

// A question with one answer that cannot be undone (delete permanently, empty the Recycle Bin)
ModalDialog {
    id: dialog

    property string text
    property string acceptText: qsTr("OK")

    signal accepted()

    LText {
        width: parent.width
        text: dialog.text
        color: Theme.textSecondary
        wrapMode: Text.Wrap
        elide: Text.ElideNone
    }

    buttons: [
        DialogButton {
            id: acceptButton

            accent: true
            text: dialog.acceptText
            onClicked: {
                dialog.close()
                dialog.accepted()
            }
        },
        DialogButton {
            text: qsTr("Cancel")
            onClicked: {
                dialog.close()
                dialog.dismissed()
            }
        }
    ]

    onOpenChanged: {
        if (open)
            Qt.callLater(() => acceptButton.forceActiveFocus())
    }
}
