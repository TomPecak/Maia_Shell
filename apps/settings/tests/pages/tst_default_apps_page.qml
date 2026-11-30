import QtQuick
import QtTest

import Maia.Apps

// The Default Apps page against the real apps service (with-apps-service.sh: Foot, Konsole and
// QTerminal; QTerminal chosen in kdeglobals). The page is made before the service has answered,
// as when Maia Settings opens on it: the terminal shown must be the chosen one, not the first.
Item {
    id: root

    width: 900
    height: 700

    Component {
        id: pageComponent

        // The page's own file, as Maia Settings loads it
        Loader {
            width: root.width
            height: root.height
            source: Qt.resolvedUrl("../../pages/defaultapps/DefaultAppsPage.qml")
        }
    }

    function findAll(item, predicate, out) {
        out = out || []
        if (!item)
            return out
        if (predicate(item))
            out.push(item)
        for (const child of item.children || [])
            findAll(child, predicate, out)
        if (item.contentItem && item.contentItem !== item && (item.children || []).indexOf(item.contentItem) < 0)
            findAll(item.contentItem, predicate, out)
        return out
    }

    function terminalField(page) {
        // A JS array model comes as a sequence (not an Array): by index
        return findAll(page, i => {
            if (i.valueRole !== "value" || !i.model || typeof i.model.length !== "number")
                return false
            for (let k = 0; k < i.model.length; ++k) {
                if (i.model[k].value === "qterminal.desktop")
                    return true
            }
            return false
        })[0]
    }

    function kdeglobals() {
        const xhr = new XMLHttpRequest()
        xhr.open("GET", "file://" + root.testRoot + "/config/kdeglobals", false)
        xhr.send()
        return xhr.responseText
    }

    // The home of the test (TEST_ROOT of with-apps-service.sh)
    property string testRoot: ""

    TestCase {
        name: "DefaultAppsPage"
        when: windowShown

        function initTestCase() {
            root.testRoot = _env("TEST_ROOT")
            verify(root.testRoot.length > 0, "TEST_ROOT")
        }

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

        // First (the tests run by name): the first page of the process, made before the service answers
        function test_1_the_chosen_terminal_is_shown() {
            // Made before the service answers
            const page = createTemporaryObject(pageComponent, root)
            tryVerify(() => terminalField(page.item) !== undefined && Apps.terminals.length === 3, 5000)
            const field = terminalField(page.item)
            tryCompare(field, "currentText", "QTerminal", 5000)
            compare(Apps.defaultTerminal, "qterminal.desktop")
        }

        function test_2_a_choice_is_saved_and_shown_again() {
            let page = createTemporaryObject(pageComponent, root)
            tryVerify(() => terminalField(page.item) !== undefined && Apps.terminals.length === 3, 5000)
            let field = terminalField(page.item)
            tryCompare(field, "currentText", "QTerminal", 5000)
            // Konsole, as a click does (the model is sorted: Foot, Konsole, QTerminal)
            field.decrementCurrentIndex()
            compare(field.currentText, "Konsole")
            tryCompare(Apps, "defaultTerminal", "org.kde.konsole.desktop", 5000)
            verify(root.kdeglobals().indexOf("TerminalService=org.kde.konsole.desktop") >= 0, root.kdeglobals())
            // A page opened again shows it
            page.destroy()
            page = createTemporaryObject(pageComponent, root)
            tryVerify(() => terminalField(page.item) !== undefined, 5000)
            field = terminalField(page.item)
            tryCompare(field, "currentText", "Konsole", 5000)
        }

        // Opened and left again and again while its requests are on their way (eight kinds ask the
        // service): their JS callbacks pass through the connection's thread and must never be
        // dropped there (it crashed one run in three: QQmlData::destroyed)
        function test_3_opened_and_left_many_times() {
            for (let i = 0; i < 40; ++i) {
                const page = pageComponent.createObject(root)
                wait(i % 4 === 0 ? 30 : 5)
                page.destroy()
                wait(0)
            }
            const page = createTemporaryObject(pageComponent, root)
            tryVerify(() => terminalField(page.item) !== undefined, 5000)
            tryCompare(terminalField(page.item), "currentText", "Konsole", 5000)
        }
    }
}
