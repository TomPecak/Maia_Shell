import QtQuick
import QtTest

import "../shell/windows/MenuKeys.js" as MenuKeys

// The keys of a tray menu: separators and disabled rows are skipped, the ends wrap round.
TestCase {
    name: "MenuKeys"

    // Show, -, (disabled), Status, Quit
    readonly property var rows: [true, false, false, true, true]

    function test_downAndUpSkipWhatCannotBePicked() {
        compare(MenuKeys.step(rows, -1, 1), 0)
        compare(MenuKeys.step(rows, 0, 1), 3)
        compare(MenuKeys.step(rows, 3, 1), 4)
        compare(MenuKeys.step(rows, 3, -1), 0)
    }

    function test_theEndsWrapRound() {
        compare(MenuKeys.step(rows, 4, 1), 0)
        compare(MenuKeys.step(rows, 0, -1), 4)
        compare(MenuKeys.step(rows, -1, -1), 4)
    }

    function test_homeAndEnd() {
        compare(MenuKeys.first(rows), 0)
        compare(MenuKeys.last(rows), 4)
        compare(MenuKeys.first([false, false, true]), 2)
    }

    function test_nothingToPick() {
        compare(MenuKeys.step([], -1, 1), -1)
        compare(MenuKeys.step([false, false], 0, 1), -1)
        compare(MenuKeys.first([false]), -1)
    }
}
