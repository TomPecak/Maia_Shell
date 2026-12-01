import QtQuick
import QtTest

import "../../qml"

// The right button on a text field: the menu opens and the selection stays (it is what the menu
// copies). A TextInput takes the right button's press itself and moves its cursor there; with a
// TapHandler for the menu, the selection was gone by the time the menu opened.
Item {
    id: root

    width: 400
    height: 120

    // What the explorer's popupTextMenu got
    QtObject {
        id: explorer

        property var field: null
        property int calls: 0

        function popupTextMenu(field, x, y) {
            explorer.field = field
            ++explorer.calls
        }
    }

    TextInput {
        id: input

        x: 10
        y: 10
        width: 300
        height: 30
        text: "/home/anna/Documents"
        selectByMouse: true
        persistentSelection: true

        TextMenuArea {
            textField: input
            explorer: explorer
        }
    }

    TestCase {
        name: "TextMenuArea"
        when: windowShown

        function init() {
            explorer.calls = 0
            explorer.field = null
            input.forceActiveFocus()
        }

        function test_the_selection_stays() {
            input.select(6, 11)
            mouseClick(input, 40, 15, Qt.RightButton)
            compare(input.selectedText, "anna/")
            compare(explorer.calls, 1)
            compare(explorer.field, input)
        }

        function test_all_selected_stays() {
            input.selectAll()
            mouseClick(input, 200, 15, Qt.RightButton)
            compare(input.selectedText, input.text)
        }

        function test_the_left_button_is_the_fields() {
            input.deselect()
            mouseDoubleClickSequence(input, 40, 15)
            verify(input.selectedText.length > 0)
            compare(explorer.calls, 0)
        }
    }
}
