import QtQuick
import QtTest

import LumenFrontend

// An icon whose name is emptied shows nothing (IconImage alone keeps its last picture), so a
// check mark that moves to another menu item leaves no second one behind: the frontends' menu of
// a shell started during a switch first checks the frontend before it, then its own.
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
                iconName: model.active ? "checkmark-symbolic" : ""
            }
        }
    }

    // The icons of a menu item (LIcon: they have a tint), the visible ones
    function shownIcons(item) {
        let count = 0
        const walk = node => {
            for (const child of node.children) {
                if (child.tint !== undefined && child.iconName !== undefined && child.iconName !== "go-next-symbolic" && child.visible)
                    ++count
                walk(child)
            }
        }
        walk(item)
        return count
    }

    TestCase {
        name: "IconCleared"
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
            compare(shownIcons(items.itemAt(0)), 0)
            compare(shownIcons(items.itemAt(1)), 1)
            frontends.setProperty(1, "active", false)
            frontends.setProperty(0, "active", true)
            compare(shownIcons(items.itemAt(0)), 1)
            compare(shownIcons(items.itemAt(1)), 0)
        }
    }
}
