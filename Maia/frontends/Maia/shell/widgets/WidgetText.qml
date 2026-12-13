import QtQuick

// Text of a widget: its color follows the material smoothly
Text {
    elide: Text.ElideRight

    Behavior on color { ColorAnimation { duration: 250 } }
}
