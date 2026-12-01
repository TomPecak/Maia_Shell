import QtQuick

// The right button on a text field opens its menu (Undo, Cut, Copy, Paste…: the explorer's
// textMenu). A MouseArea above the field, not a TapHandler: a TextInput takes the right button's
// press itself and puts its cursor there, which ends the selection the menu is for (select, right
// click, Copy). Here the press never reaches the field; the left button stays the field's.
MouseArea {
    id: area

    // The TextInput or TextField this area lies on
    required property Item textField
    required property var explorer

    anchors.fill: parent
    acceptedButtons: Qt.RightButton
    cursorShape: Qt.IBeamCursor
    onClicked: mouse => {
        if (area.explorer)
            area.explorer.popupTextMenu(area.textField, mouse.x, mouse.y)
    }
}
