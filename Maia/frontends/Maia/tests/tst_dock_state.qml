import QtCore
import QtQuick
import QtTest

// Where the dock rests: a new installation (nothing saved yet) puts it at the left edge, a saved
// edge wins, an unknown name falls back to the left edge.
Item {
    id: root

    TestCase {
        name: "DockState"

        // A DockState with the given settings file
        function make(file) {
            const state = createTemporaryQmlObject(
                'import QtQuick; import "' + Qt.resolvedUrl("../shell/dock") + '"; DockState { settings.location: "' + file + '" }', root)
            verify(state !== null)
            return state
        }

        // Nothing saved yet, as after a new installation: a file that cannot exist
        readonly property string newFile: "file:///nonexistent/maia-tst-dock-state.conf"
        // The test's own file (XDG_CONFIG_HOME of the test: in the build tree)
        readonly property string savedFile: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/tst-dock-state.conf"

        function test_aNewInstallation_putsTheDockAtTheLeftEdge() {
            compare(make(newFile).edge, Qt.LeftEdge)
        }

        function test_aSavedEdgeWins() {
            const state = make(savedFile)
            state.setEdge(Qt.RightEdge)
            compare(state.edge, Qt.RightEdge)
            // Settings writes a little later: the next start reads it from the file then
            tryVerify(() => make(savedFile).edge === Qt.RightEdge, 3000, "the next start reads the saved edge")

            state.setEdge(Qt.TopEdge)
            compare(state.edge, Qt.TopEdge)
        }

        function test_anUnknownName_fallsBackToTheLeftEdge() {
            const state = make(newFile)
            state.settings.edge = "middle"
            compare(state.edge, Qt.LeftEdge)
        }
    }
}
