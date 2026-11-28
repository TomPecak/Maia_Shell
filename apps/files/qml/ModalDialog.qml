import QtQuick
import QtQuick.Layouts

import LumenFrontend

// A question inside the window (Fluent "content dialog"): the window dims, a card in the middle
// with a title, the content and the buttons. Escape or a click beside it is "cancel".
// The window's own: it covers the window it is in, not the screen.
Item {
    id: dialog

    property bool open: false
    property string title
    // The content, between the title and the buttons
    default property alias content: body.data
    // The buttons, at the bottom right; the first is the default one (Enter)
    property alias buttons: buttonRow.data
    property int cardWidth: 440

    signal dismissed()

    function close() {
        open = false
    }

    visible: opacity > 0
    opacity: open ? 1 : 0
    // While it fades out it still takes the mouse: the click that closed it must not reach the
    // rows below (the answer's click selected the file under the button)
    enabled: visible

    Behavior on opacity { NumberAnimation { duration: Theme.durationFast; easing.type: Theme.easingStandard } }

    onOpenChanged: {
        if (open)
            card.forceActiveFocus()
    }

    // The window behind: dimmed, a click on it cancels
    Rectangle {
        anchors.fill: parent
        color: Qt.rgba(0, 0, 0, Theme.dark ? 0.45 : 0.3)

        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.AllButtons
            onPressed: {
                dialog.close()
                dialog.dismissed()
            }
            onWheel: wheel => wheel.accepted = true
        }
    }

    Rectangle {
        id: card

        anchors.centerIn: parent
        width: Math.min(dialog.cardWidth, dialog.width - 2 * Theme.spacingXL)
        height: column.implicitHeight
        radius: Theme.radiusMedium
        color: Theme.surface
        border.width: 1
        border.color: Theme.stroke
        scale: dialog.open ? 1 : 0.96

        Behavior on scale { NumberAnimation { duration: Theme.durationFast; easing.type: Theme.easingStandard } }

        Keys.onEscapePressed: {
            dialog.close()
            dialog.dismissed()
        }

        // Clicks on the card stay on it
        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.AllButtons
        }

        ColumnLayout {
            id: column

            width: parent.width
            spacing: 0

            LText {
                Layout.fillWidth: true
                Layout.margins: Theme.spacingXL
                Layout.bottomMargin: Theme.spacingM
                text: dialog.title
                font.pixelSize: Theme.fontSubtitle
                font.weight: Font.DemiBold
                wrapMode: Text.Wrap
                elide: Text.ElideNone
            }

            Item {
                id: body

                Layout.fillWidth: true
                Layout.leftMargin: Theme.spacingXL
                Layout.rightMargin: Theme.spacingXL
                implicitHeight: childrenRect.height
            }

            // The buttons on a band of their own, as Fluent dialogs have them
            Rectangle {
                Layout.fillWidth: true
                Layout.topMargin: Theme.spacingXL
                implicitHeight: buttonRow.implicitHeight + 2 * Theme.spacingXL
                color: Theme.windowChrome
                bottomLeftRadius: Theme.radiusMedium
                bottomRightRadius: Theme.radiusMedium

                RowLayout {
                    id: buttonRow

                    anchors.right: parent.right
                    anchors.rightMargin: Theme.spacingXL
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Theme.spacingS
                }
            }
        }
    }
}
