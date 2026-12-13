import QtQuick

import MaiaFrontend

// The column of widgets in the top right corner of the desktop: a grid two units wide. A widget
// takes one unit (small), two side by side (wide) or two by two (large), as on the iPadOS home
// screen; it places itself with `column`, `row`, `columns` and `rows` (WidgetCard).
//
// The unit: big enough for a clock face read at a glance and two lines of text beside large digits,
// small enough that the column (two units) takes about a sixth of a Full HD screen and leaves the
// rest to the windows; the corners and the gap as iPadOS's widgets have them at this size. The
// column keeps clear of the dock's strip when the dock rests at the top or on the right.
Item {
    id: grid

    readonly property int unit: 160
    readonly property int gap: 16
    readonly property int columns: 2
    readonly property int margin: 20
    readonly property int radius: 22
    // What lies under the widgets (the wallpaper), for the glass of a card
    property Item backdrop: null

    // The left (top) of a cell, and the length of a span of cells
    function cellAt(index) {
        return index * (unit + gap)
    }
    function span(count) {
        return count * unit + (count - 1) * gap
    }

    anchors.top: parent.top
    anchors.right: parent.right
    anchors.topMargin: margin + (ShellState.dockEdge === Qt.TopEdge ? ShellState.dockStrip : 0)
    anchors.rightMargin: margin + (ShellState.dockEdge === Qt.RightEdge ? ShellState.dockStrip : 0)
    width: span(columns)
    height: childrenRect.height

    // The dock moving to another edge: the column follows as the dock does
    Behavior on anchors.topMargin { NumberAnimation { duration: 450; easing.type: Easing.OutQuart } }
    Behavior on anchors.rightMargin { NumberAnimation { duration: 450; easing.type: Easing.OutQuart } }
}
