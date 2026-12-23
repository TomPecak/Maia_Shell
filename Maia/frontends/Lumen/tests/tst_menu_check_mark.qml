import QtQuick
import QtTest

import LumenFrontend

// An icon whose name is emptied shows nothing (IconImage alone keeps its last picture). A menu's
// choice (checkColumn, checked: the frontends' menu of a shell started during a switch first checks
// the frontend before it, then its own) moves its check mark and leaves none behind; a click does
// not break the binding to the model.
Item {
    id: root

    width: 300
    height: 200

    property bool callerShows: true

    LIcon {
        id: icon

        iconName: "checkmark-symbolic"
        // As a caller hides it now and then
        visible: root.callerShows
    }

    ListModel {
        id: frontends

        ListElement { name: "Lumen"; active: false }
        ListElement { name: "Maia"; active: true }
    }

    Column {
        id: menu

        y: 40
        width: 200

        Repeater {
            id: items

            model: frontends

            delegate: LMenuItem {
                required property var model

                width: menu.width
                text: model.name
                checkColumn: true
                checked: model.active
            }
        }
    }

    // Whether a menu item shows its check mark
    function checkMarkShown(item) {
        const find = node => {
            for (const child of node.children) {
                if (child.objectName === "checkMark")
                    return child
                const found = find(child)
                if (found)
                    return found
            }
            return null
        }
        return find(item).visible
    }

    TestCase {
        name: "MenuCheckMark"
        when: windowShown

        function test_anEmptiedNameHidesTheIcon() {
            verify(icon.visible)
            icon.iconName = ""
            verify(!icon.visible)
            icon.iconName = "checkmark-symbolic"
            verify(icon.visible)
            // The caller's own choice still applies
            root.callerShows = false
            verify(!icon.visible)
            root.callerShows = true
            verify(icon.visible)
        }

        function test_theCheckMarkMovesToTheOtherItem() {
            verify(!checkMarkShown(items.itemAt(0)))
            verify(checkMarkShown(items.itemAt(1)))
            frontends.setProperty(1, "active", false)
            frontends.setProperty(0, "active", true)
            verify(checkMarkShown(items.itemAt(0)))
            verify(!checkMarkShown(items.itemAt(1)))
            compare(items.itemAt(0).Accessible.checked, true)
        }

        function test_aClickLeavesTheModelInCharge() {
            const item = items.itemAt(1)
            mouseClick(item)
            // Not checkable: the click asks (the menu's onClicked), the model decides
            compare(item.checked, frontends.get(1).active)
            frontends.setProperty(0, "active", false)
            frontends.setProperty(1, "active", true)
            verify(item.checked)
            verify(checkMarkShown(item))
        }
    }
}
