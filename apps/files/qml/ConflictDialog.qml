pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

import LumenFrontend
import Maia.Files

// A job's question: an item goes where one of the same name is. Both shown side by side (what
// comes, what is there), the answers as Explorer and Dolphin give them: replace (a folder: merge),
// skip, keep both (the new one gets a free name), and "for all" for the job's next conflicts.
ModalDialog {
    id: dialog

    property FileJob job: null
    readonly property var source: job ? job.conflictSource : ({})
    readonly property var existing: job ? job.conflictExisting : ({})
    readonly property bool folders: source.isDir === true && existing.isDir === true

    function answer(choice) {
        const current = job
        open = false
        if (current)
            current.resolve(choice, forAll.checked)
    }

    open: job !== null
    cardWidth: 520
    title: folders ? qsTr("This folder already has a folder named “%1”").arg(source.name || "")
                   : qsTr("This folder already has a file named “%1”").arg(source.name || "")
    onDismissed: answer(FileJob.Cancel)
    onOpenChanged: forAll.checked = false

    ColumnLayout {
        width: parent.width
        spacing: Theme.spacingM

        LText {
            Layout.fillWidth: true
            text: dialog.folders ? qsTr("Merging puts the items of both into one; files of the same name are replaced.")
                                 : qsTr("Replacing it overwrites the file that is there.")
            color: Theme.textSecondary
            wrapMode: Text.Wrap
            elide: Text.ElideNone
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.spacingM

            Side { title: qsTr("New"); entry: dialog.source }
            Side { title: qsTr("Already there"); entry: dialog.existing }
        }

        // For all: the same answer to the job's other conflicts
        Item {
            Layout.fillWidth: true
            implicitHeight: 28

            Rectangle {
                id: box

                anchors.verticalCenter: parent.verticalCenter
                width: 18
                height: 18
                radius: Theme.radiusSmall
                color: forAll.checked ? Theme.accent : "transparent"
                border.width: forAll.checked ? 0 : 1
                border.color: Theme.textSecondary

                LIcon {
                    anchors.centerIn: parent
                    iconName: "checkmark-symbolic"
                    size: 12
                    tint: Theme.onAccent
                    visible: forAll.checked
                }
            }

            LText {
                anchors.left: box.right
                anchors.leftMargin: Theme.spacingS
                anchors.verticalCenter: parent.verticalCenter
                text: qsTr("Do this for all conflicts")
            }

            MouseArea {
                id: forAll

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
            text: dialog.folders ? qsTr("Merge") : qsTr("Replace")
            onClicked: dialog.answer(FileJob.Replace)
        },
        DialogButton {
            text: qsTr("Keep both")
            onClicked: dialog.answer(FileJob.KeepBoth)
        },
        DialogButton {
            text: qsTr("Skip")
            onClicked: dialog.answer(FileJob.Skip)
        },
        DialogButton {
            text: qsTr("Cancel")
            onClicked: dialog.answer(FileJob.Cancel)
        }
    ]

    component Side: Rectangle {
        id: side

        property string title
        property var entry: ({})

        Layout.fillWidth: true
        Layout.preferredWidth: 1
        implicitHeight: sideColumn.implicitHeight + 2 * Theme.spacingM
        radius: Theme.radiusSmall
        color: Theme.card
        border.width: 1
        border.color: Theme.stroke

        ColumnLayout {
            id: sideColumn

            anchors.fill: parent
            anchors.margins: Theme.spacingM
            spacing: Theme.spacingXS

            LText {
                text: side.title
                font.pixelSize: Theme.fontCaption
                color: Theme.textSecondary
            }

            RowLayout {
                spacing: Theme.spacingS

                LIcon {
                    tinted: false
                    size: 32
                    iconName: Explorer.fileIcon(side.entry.iconName || "", side.entry.genericIconName || "", side.entry.isDir === true)
                }

                ColumnLayout {
                    spacing: 0

                    LText {
                        Layout.fillWidth: true
                        text: side.entry.isDir ? qsTr("Folder") : Explorer.formatSize(side.entry.size || 0)
                    }

                    LText {
                        Layout.fillWidth: true
                        text: Explorer.formatDate(side.entry.modified || 0)
                        font.pixelSize: Theme.fontCaption
                        color: Theme.textSecondary
                    }
                }
            }
        }
    }
}
