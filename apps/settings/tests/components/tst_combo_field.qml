import QtQuick
import QtTest

import "../../qml"

// ComboField's value: the item of that value is the current one, whatever comes first, the value
// or the model. A service gives both in one change (the terminals and the default one); the item
// shown must never be the first one instead (Foot instead of the user's QTerminal).
Item {
    id: root

    width: 400
    height: 200

    property var items: []
    property var chosen

    ComboField {
        id: field

        model: root.items.map(t => ({ text: t, value: t.toLowerCase() + ".desktop" }))
        value: root.chosen
    }

    TestCase {
        name: "ComboField"
        when: windowShown

        function init() {
            root.items = []
            root.chosen = undefined
        }

        function test_value_before_its_model() {
            root.chosen = "qterminal.desktop"
            compare(field.currentIndex, -1)
            root.items = ["Foot", "Konsole", "QTerminal"]
            // Once the box has taken its new model (Qt.callLater), never the first item after it
            wait(0)
            compare(field.currentIndex, 2)
            compare(field.currentText, "QTerminal")
        }

        function test_model_before_its_value() {
            root.items = ["Foot", "Konsole", "QTerminal"]
            root.chosen = "konsole.desktop"
            compare(field.currentText, "Konsole")
        }

        function test_a_new_model_with_the_same_value() {
            root.items = ["Foot", "QTerminal"]
            root.chosen = "qterminal.desktop"
            wait(0)
            compare(field.currentText, "QTerminal")
            // Another terminal installed before it: the value stays shown
            root.items = ["Alacritty", "Foot", "Konsole", "QTerminal"]
            wait(0)
            compare(field.currentIndex, 3)
            root.items = ["QTerminal"]
            wait(0)
            compare(field.currentIndex, 0)
        }

        function test_a_value_not_in_the_model_shows_none() {
            root.items = ["Foot", "Konsole"]
            root.chosen = "qterminal.desktop"
            compare(field.currentIndex, -1)
            compare(field.displayText, "")
        }

        function test_the_user_chooses_then_the_value_follows() {
            root.items = ["Foot", "Konsole", "QTerminal"]
            root.chosen = "foot.desktop"
            // As a click does (in C++: the binding to the value stays)
            field.incrementCurrentIndex()
            field.incrementCurrentIndex()
            compare(field.currentText, "QTerminal")
            root.chosen = "qterminal.desktop"
            compare(field.currentIndex, 2)
            // Another value from the service: shown
            root.chosen = "foot.desktop"
            compare(field.currentIndex, 0)
            // A choice not saved (the value stays): showValue() puts the value's item back
            field.incrementCurrentIndex()
            compare(field.currentIndex, 1)
            field.showValue()
            compare(field.currentIndex, 0)
        }
    }
}
