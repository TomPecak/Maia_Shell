import QtQuick
import QtTest

import Maia.SettingsKit
import Maia.Autostart

// The Startup Apps page against the real session and apps services (with-session-service.sh: the
// user's "Notes", the system's "Backup"; with-apps-service.sh: Foot, Konsole, QTerminal). What a
// user does: a switch turned off (shown at once, written as the user's copy), the user's own entry
// removed with its undo message, an app added through the search of the dialog.
Item {
    id: root

    width: 900
    height: 700

    // The frame's message at the bottom: the last one asked for, to dismiss or undo as a user would
    property var toast: null

    Connections {
        target: SettingsApp

        function onToastRequested(text, actionText, onAction, onDismissed) {
            root.toast = { text: text, actionText: actionText, onAction: onAction, onDismissed: onDismissed }
        }
    }

    Component {
        id: pageComponent

        // The page's own file, as Maia Settings loads it
        Loader {
            width: root.width
            height: root.height
            source: Qt.resolvedUrl("../../pages/autostart/AutostartPage.qml")
        }
    }

    // Items and popups: a popup is in its parent's data, its items under its contentItem
    function findAll(object, predicate, out) {
        out = out || []
        if (!object)
            return out
        if (predicate(object))
            out.push(object)
        const children = object.data !== undefined ? object.data : (object.children || [])
        for (let i = 0; i < children.length; ++i)
            findAll(children[i], predicate, out)
        if (object.contentItem && object.contentItem !== object && Array.prototype.indexOf.call(children, object.contentItem) < 0)
            findAll(object.contentItem, predicate, out)
        return out
    }

    function find(object, name) {
        return findAll(object, o => o.objectName === name)[0]
    }

    function readFile(path) {
        const xhr = new XMLHttpRequest()
        xhr.open("GET", "file://" + path, false)
        xhr.send()
        return xhr.status === 200 || xhr.status === 0 ? xhr.responseText : ""
    }

    property string testRoot: ""

    TestCase {
        name: "AutostartPage"
        when: windowShown

        // An environment variable (QML has no other way to read one)
        function _env(name) {
            const xhr = new XMLHttpRequest()
            xhr.open("GET", "file:///proc/self/environ", false)
            xhr.send()
            for (const entry of xhr.responseText.split("\0")) {
                if (entry.startsWith(name + "="))
                    return entry.substring(name.length + 1)
            }
            return ""
        }

        function initTestCase() {
            root.testRoot = _env("TEST_ROOT")
            verify(root.testRoot.length > 0, "TEST_ROOT")
        }

        function test_1_the_entries() {
            const page = createTemporaryObject(pageComponent, root)
            tryVerify(() => Autostart.connected, 5000)
            tryVerify(() => find(page.item, "entry:notes.desktop") !== undefined, 5000)
            const notes = find(page.item, "entry:notes.desktop")
            const backup = find(page.item, "entry:org.example.backup.desktop")
            verify(backup !== undefined)
            compare(notes.title, "Notes")
            compare(notes.description, "Your notes at hand")
            // The user's app first; the system's background service below, folded
            verify(notes.visible)
            verify(!backup.visible)
            const header = find(page.item, "servicesHeader")
            verify(header.mapToItem(page.item, 0, 0).y > notes.mapToItem(page.item, 0, 0).y)
            mouseClick(header)
            verify(backup.visible)
            tryVerify(() => backup.mapToItem(page.item, 0, 0).y > header.mapToItem(page.item, 0, 0).y, 1000)
            mouseClick(header)
            verify(!backup.visible)
            mouseClick(header)
            // Only the user's own can be removed
            verify(find(notes, "remove").visible)
            verify(!find(backup, "remove").visible)
            verify(find(backup, "switch").checked)
        }

        function test_2_a_switch_turned_off() {
            const page = createTemporaryObject(pageComponent, root)
            tryVerify(() => find(page.item, "entry:org.example.backup.desktop") !== undefined, 5000)
            const backup = find(page.item, "entry:org.example.backup.desktop")
            mouseClick(find(page.item, "servicesHeader"))
            const toggle = find(backup, "switch")
            mouseClick(toggle)
            // At once, before the service answers (enabledIds too: it shows what the page shows)
            verify(!toggle.checked)
            verify(Autostart.enabledIds.indexOf("org.example.backup.desktop") < 0)
            const file = root.testRoot + "/config/autostart/org.example.backup.desktop"
            tryVerify(() => root.readFile(file).indexOf("Hidden=true") >= 0, 5000)
            // The card is a target too: on again
            mouseClick(backup, 40, backup.height / 2)
            verify(toggle.checked)
            tryVerify(() => root.readFile(file).indexOf("Hidden=true") < 0, 5000)
            wait(300)
            verify(toggle.checked)
            verify(Autostart.enabledIds.indexOf("org.example.backup.desktop") >= 0)
        }

        function test_3_removed_with_undo() {
            const page = createTemporaryObject(pageComponent, root)
            tryVerify(() => find(page.item, "entry:notes.desktop") !== undefined, 5000)
            const notes = find(page.item, "entry:notes.desktop")
            root.toast = null
            mouseClick(find(notes, "remove"))
            // The row goes at once; the file stays while the message can undo it
            verify(!notes.visible)
            verify(root.toast !== null)
            compare(root.toast.actionText, "Undo")
            root.toast.onAction()
            verify(notes.visible)
            verify(Autostart.ids.indexOf("notes.desktop") >= 0)

            mouseClick(find(notes, "remove"))
            verify(!notes.visible)
            root.toast.onDismissed()
            tryVerify(() => Autostart.ids.indexOf("notes.desktop") < 0, 5000)
            tryVerify(() => find(page.item, "entry:notes.desktop") === undefined, 5000)
            compare(root.readFile(root.testRoot + "/config/autostart/notes.desktop"), "")
        }

        function test_4_an_app_added() {
            const page = createTemporaryObject(pageComponent, root)
            tryVerify(() => Autostart.connected && find(page.item, "addAppButton") !== undefined, 5000)
            mouseClick(find(page.item, "addAppButton"))
            const dialog = findAll(page.item, o => o.primaryText === "Add" && o.chosen !== undefined)[0]
            verify(dialog !== undefined)
            tryVerify(() => dialog.opened, 5000)
            const search = find(dialog, "search")
            tryVerify(() => search.activeFocus, 5000)
            keyClick("k")
            keyClick("o")
            keyClick("n")
            tryCompare(dialog, "chosen", "org.kde.konsole.desktop", 5000)
            keyClick(Qt.Key_Return)
            tryVerify(() => !dialog.visible, 5000)
            tryVerify(() => find(page.item, "entry:org.kde.konsole.desktop") !== undefined, 5000)
            verify(root.readFile(root.testRoot + "/config/autostart/org.kde.konsole.desktop").indexOf("Name=Konsole") >= 0)

            // Again: Konsole starts already, it cannot be chosen
            dialog.ask()
            tryVerify(() => dialog.opened, 5000)
            keyClick("k")
            keyClick("o")
            keyClick("n")
            wait(100)
            compare(dialog.chosen, "")
            verify(!dialog.primaryEnabled)
            dialog.close()
        }
    }
}
