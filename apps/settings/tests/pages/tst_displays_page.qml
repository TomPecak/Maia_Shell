import QtQuick
import QtTest

import Maia.Displays

// The Displays page against the real displays service on its fake backend (with-displays-service.sh:
// the 27" monitor at 0,0 at 125 %, primary; the laptop's panel to its right at 100 %). What a user
// does: a display chosen on the drawing, a display dragged to the other side, a scale applied then
// reverted (by the button and by Escape), a new arrangement applied and kept, a display turned off
// and found again in the list of displays to turn it on.
Item {
    id: root

    width: 1000
    height: 900

    Component {
        id: pageComponent

        // The page's own file, as Maia Settings loads it
        Loader {
            width: root.width
            height: root.height
            source: Qt.resolvedUrl("../../pages/displays/DisplaysPage.qml")
        }
    }

    // Items and popups: a popup is in its parent's data, its items under its contentItem
    function findAll(object, predicate, out) {
        out = out || []
        if (!object)
            return out
        if (predicate(object))
            out.push(object)
        const children = Array.isArray(object.data) || (object.data && typeof object.data === "object") ? object.data : (object.children || [])
        for (let i = 0; i < children.length; ++i)
            findAll(children[i], predicate, out)
        if (object.contentItem && object.contentItem !== object && Array.prototype.indexOf.call(children, object.contentItem) < 0)
            findAll(object.contentItem, predicate, out)
        return out
    }

    function find(object, name) {
        return findAll(object, o => o.objectName === name)[0]
    }

    TestCase {
        name: "DisplaysPage"
        when: windowShown

        // The page with both displays drawn
        function _open() {
            const page = createTemporaryObject(pageComponent, root)
            tryVerify(() => Displays.connected && Displays.canConfigure, 5000)
            const layout = find(page.item, "displayLayout")
            tryCompare(layout, "count", 2, 5000)
            tryVerify(() => find(page.item, "tile1") !== undefined && find(page.item, "tile1").width > 0, 5000)
            return { page: page.item, layout: layout }
        }

        function _row(layout, builtIn) {
            for (let row = 0; row < layout.count; ++row) {
                if (layout.data(layout.index(row, 0), DisplayLayout.BuiltInRole) === builtIn)
                    return row
            }
            return -1
        }

        function _value(layout, row, role) {
            return layout.data(layout.index(row, 0), role)
        }

        // The scale of a display as the service has it (what a shell sees)
        function _serviceScale(builtIn) {
            const outputs = Displays.outputs
            for (let row = 0; row < outputs.rowCount(); ++row) {
                if (outputs.data(outputs.index(row, 0), OutputsModel.BuiltInRole) === builtIn)
                    return outputs.data(outputs.index(row, 0), OutputsModel.ScaleRole)
            }
            return undefined
        }

        // Scrolled into sight first, as a user would (the page is taller than the window)
        function _click(page, item) {
            // Laid out first: a row that just appeared (Apply) has its place after the next polish
            waitForRendering(page)
            const flick = page.contentItem
            const y = item.mapToItem(flick.contentItem, 0, 0).y
            if (y < flick.contentY || y + item.height > flick.contentY + flick.height)
                flick.contentY = Math.max(0, Math.min(y - 40, flick.contentHeight - flick.height))
            waitForRendering(page)
            mouseClick(item)
        }

        function _button(dialog, text) {
            return findAll(dialog, o => o.text === text && o.clicked !== undefined)[0]
        }

        function test_1_what_is_shown() {
            const { page, layout } = _open()
            const monitor = find(page, "tile" + _row(layout, false))
            const laptop = find(page, "tile" + _row(layout, true))
            // Drawn to scale, side by side: 3072 and 1920 logical pixels wide
            verify(monitor.visible && laptop.visible)
            fuzzyCompare(monitor.width / laptop.width, 3072 / 1920, 0.02)
            verify(laptop.x > monitor.x)
            // The primary display is chosen at first: its name over its settings, its scale
            compare(find(page, "selectedGroup").title, "Dell 27″")
            compare(find(page, "primaryField").value, _row(layout, false))
            verify(find(page, "scale125").chosen)
            verify(find(page, "scale300") !== undefined)
            // Nothing changed: nothing to apply
            verify(!find(page, "applyRow").visible)
        }

        function test_2_a_display_chosen() {
            const { page, layout } = _open()
            _click(page, find(page, "tile" + _row(layout, true)))
            compare(find(page, "selectedGroup").title, "Built-in display")
            // A 1080p panel: 100 % to 175 %
            tryVerify(() => find(page, "scale175") !== undefined)
            verify(find(page, "scale100").chosen)
            verify(find(page, "scale200") === undefined)
            verify(!layout.dirty)
        }

        function test_3_dragged_to_the_other_side() {
            const { page, layout } = _open()
            const laptopRow = _row(layout, true)
            const monitorRow = _row(layout, false)
            const laptop = find(page, "tile" + laptopRow)
            const monitor = find(page, "tile" + monitorRow)
            // Its middle taken to the left of the monitor
            mouseDrag(laptop, laptop.width / 2, laptop.height / 2, -(monitor.width + laptop.width / 2), 10)
            tryVerify(() => layout.dirty, 2000)
            // Snapped edge to edge from 0,0: the laptop, then the monitor
            compare(_value(layout, laptopRow, DisplayLayout.XRole), 0)
            compare(_value(layout, monitorRow, DisplayLayout.XRole), 1920)
            compare(find(page, "selectedGroup").title, "Built-in display")
            tryVerify(() => laptop.x < monitor.x, 2000)
            verify(find(page, "applyRow").visible)
            _click(page, find(page, "resetButton"))
            verify(!layout.dirty)
            compare(_value(layout, laptopRow, DisplayLayout.XRole), 3072)
            verify(!find(page, "applyRow").visible)
        }

        function test_4_applied_then_reverted() {
            const { page, layout } = _open()
            const laptopRow = _row(layout, true)
            _click(page, find(page, "tile" + laptopRow))
            tryVerify(() => find(page, "scale150") !== undefined)
            // Its buttons laid out
            waitForRendering(page)
            _click(page, find(page, "scale150"))
            verify(layout.dirty)
            _click(page, find(page, "applyButton"))
            const dialog = find(page, "keepDialog")
            tryVerify(() => dialog.opened, 5000)
            verify(layout.confirming)
            // The service took it
            tryVerify(() => _serviceScale(true) === 1.5, 5000)
            mouseClick(_button(dialog, "Revert"))
            tryVerify(() => !dialog.visible, 5000)
            verify(!layout.confirming)
            tryCompare(layout, "busy", false, 5000)
            compare(_value(layout, laptopRow, DisplayLayout.ScaleRole), 1.0)
            tryVerify(() => _serviceScale(true) === 1.0, 5000)
            verify(!layout.dirty)

            // Escape is a revert as well
            _click(page, find(page, "scale125"))
            _click(page, find(page, "applyButton"))
            tryVerify(() => dialog.opened, 5000)
            keyClick(Qt.Key_Escape)
            tryVerify(() => !dialog.visible, 5000)
            verify(!layout.confirming)
            tryCompare(layout, "busy", false, 5000)
            compare(_value(layout, laptopRow, DisplayLayout.ScaleRole), 1.0)
        }

        function test_5_applied_and_kept() {
            const { page, layout } = _open()
            const laptopRow = _row(layout, true)
            const laptop = find(page, "tile" + laptopRow)
            const monitor = find(page, "tile" + _row(layout, false))
            mouseDrag(laptop, laptop.width / 2, laptop.height / 2, -(monitor.width + laptop.width / 2), 10)
            tryVerify(() => layout.dirty, 2000)
            _click(page, find(page, "applyButton"))
            const dialog = find(page, "keepDialog")
            tryVerify(() => dialog.opened, 5000)
            mouseClick(_button(dialog, "Keep Changes"))
            tryVerify(() => !dialog.visible, 5000)
            // Remembered for this set of displays; the page follows the displays as they are now
            tryVerify(() => Displays.remembered, 5000)
            tryVerify(() => !layout.dirty, 5000)
            // The service lists the displays left to right: the laptop's row is the first now
            compare(_row(layout, true), 0)
            compare(_value(layout, 0, DisplayLayout.XRole), 0)
            compare(_value(layout, 1, DisplayLayout.XRole), 1920)
            compare(find(page, "tile0").width < find(page, "tile1").width, true)
        }

        function test_6_turned_off_and_on_again() {
            let { page, layout } = _open()
            const laptopId = _value(layout, _row(layout, true), DisplayLayout.IdRole)
            // Off: the switch of the built-in display, applied and kept
            _click(page, find(page, "display" + _row(layout, true)))
            compare(find(page, "selectedGroup").title, "Built-in display")
            _click(page, find(page, "enabledSwitch"))
            _click(page, find(page, "applyButton"))
            let dialog = find(page, "keepDialog")
            tryVerify(() => dialog.opened, 5000)
            mouseClick(_button(dialog, "Keep Changes"))
            tryVerify(() => !dialog.visible, 5000)
            tryVerify(() => !layout.dirty, 5000)

            // The page opened again: the display is not drawn, but it is in the list, "Off"
            ;({ page, layout } = _open())
            const laptopRow = _row(layout, true)
            verify(!_value(layout, laptopRow, DisplayLayout.EnabledRole))
            verify(!find(page, "tile" + laptopRow).visible)
            const entry = find(page, "display" + laptopRow)
            verify(entry.visible)
            compare(entry.description, "Off")
            // Chosen from the list and turned on again
            _click(page, entry)
            compare(find(page, "selectedGroup").title, "Built-in display")
            verify(find(page, "enabledSwitch").visible && !find(page, "enabledSwitch").checked)
            _click(page, find(page, "enabledSwitch"))
            tryVerify(() => find(page, "tile" + laptopRow).visible)
            _click(page, find(page, "applyButton"))
            dialog = find(page, "keepDialog")
            tryVerify(() => dialog.opened, 5000)
            mouseClick(_button(dialog, "Keep Changes"))
            tryVerify(() => !dialog.visible, 5000)
            // The service has it on
            tryVerify(() => {
                const outputs = Displays.outputs
                for (let row = 0; row < outputs.rowCount(); ++row) {
                    const index = outputs.index(row, 0)
                    if (outputs.data(index, OutputsModel.IdRole) === laptopId)
                        return outputs.data(index, OutputsModel.EnabledRole) === true
                }
                return false
            }, 5000)
        }
    }
}
