import QtQuick
import QtQuick.Effects
import QtQuick.Layouts
import QtQuick.Templates as T
import Maia.Apps
import Maia.Windows as Windows

import Maia.Backend as Maia
import MaiaFrontend

// Draggable dock which snaps to the nearest screen edge when it is released.
//
// The dock shows the pinned applications and the running ones, one button per application (all
// its windows together), like the macOS Dock. The windows come from the Maia window service
// (Maia.Windows: TasksModel with the API of the Plasma task manager, the same model as the taskbar
// of Lumen); the pinned ones from the apps service (`pins`: Maia's own list "dock"). A pinned application keeps its button whether it runs or not, a dot under it
// while it runs. A right click opens its menu (DockMenu: a new window, Keep in Dock or Remove from
// Dock, close); dragging a button along the dock pins it where it is dropped.
//
// The last button opens the App Library (shell/library/AppLibrary.qml), like the App Library
// icon at the end of the dock of iPadOS.
//
// The dock has to be placed directly in a full-screen item (normally the window
// content item), its parent defines the area in which the dock can be moved.
// Window-wide parts (the App Library itself) belong to the window, see LayerTop.qml.
Rectangle {
    id: dock

    // --- Public API ---

    // Size across the edge the dock is attached to
    property real shortSize: 80
    // Distance between the dock border and its buttons, and between the buttons
    property real padding: 10
    property real spacing: 10
    // Size of the (square) buttons
    readonly property real buttonSize: shortSize - 2 * padding
    // Size along the edge, follows the number of buttons
    property real longSize: (vertical ? buttonsLayout.implicitHeight : buttonsLayout.implicitWidth)
                            + 2 * padding
    // Distance from the screen edge; the window reserves the same gap on the other side of the
    // dock as well (LayerTop.qml)
    property real edgeMargin: 8
    // Edge the dock is attached to: Qt.TopEdge, Qt.BottomEdge, Qt.LeftEdge or Qt.RightEdge
    property int edge: Qt.TopEdge
    // Whether the App Library is open
    property bool libraryOpen: false
    // The pinned applications: Maia's own list of the apps service (scope Frontend; Maia names
    // itself for now, TODO.md item 9). The defaults start it only once.
    readonly property PinnedApps pins: PinnedApps {
        scope: PinnedApps.Frontend
        frontend: "org.maia.maia"
        panel: "dock"
        defaults: [
            "org.maia.files.desktop",
            ["firefox.desktop", "firefox_firefox.desktop", "org.mozilla.firefox.desktop"],
            "org.maia.settings.desktop"
        ]
    }

    // The menu of an application (also the App Library's): at a point of `item`, away from the edge
    function openMenu(application, item) {
        const p = edge === Qt.LeftEdge ? item.mapToItem(null, item.width, item.height / 2)
                : edge === Qt.RightEdge ? item.mapToItem(null, 0, item.height / 2)
                : edge === Qt.TopEdge ? item.mapToItem(null, item.width / 2, item.height)
                : item.mapToItem(null, item.width / 2, 0)
        dockMenu.popup(application, p.x, p.y, edge)
    }
    // The App Library button, the library grows out of it
    readonly property T.Control libraryButton: libraryButton

    // The App Library (and the session screen) take the keyboard while they are open; the window
    // that was active before gets it back when they close without launching anything
    onLibraryOpenChanged: {
        if (libraryOpen)
            rememberFocus()
    }

    // Remembers the active window, before an overlay of the dock window takes the keyboard
    function rememberFocus() {
        d.windowBeforeOverlay = d.activeWindow()
    }

    // Gives the keyboard back to the window remembered by rememberFocus()
    function returnFocus() {
        const window = d.windowBeforeOverlay
        d.windowBeforeOverlay = null
        if (window && window.valid)
            tasksModel.requestActivate(window)
    }

    readonly property bool vertical: edge === Qt.LeftEdge || edge === Qt.RightEdge
    readonly property bool dragging: d.dragging

    // Final size for the current edge (width/height are animated towards it)
    readonly property real targetWidth: vertical ? shortSize : longSize
    readonly property real targetHeight: vertical ? longSize : shortSize

    // --- Appearance ---

    radius: 25
    color: Theme.dock
    border.width: 1
    border.color: Theme.hairline

    Behavior on color {
        ColorAnimation { duration: Theme.modeChangeDuration }
    }

    // Below the dock (a child with a negative z is drawn below its parent)
    RectangularShadow {
        z: -1
        anchors.fill: parent
        radius: dock.radius
        offset.y: 6
        blur: 28
        color: Qt.rgba(0, 0, 0, Theme.dark ? 0.45 : 0.18)
    }

    // "Pressed" effect while the dock is grabbed
    scale: dragArea.pressed ? 0.97 : 1.0
    Behavior on scale { NumberAnimation { duration: 250; easing.type: Easing.OutQuart } }

    // --- Geometry ---

    width: targetWidth
    height: targetHeight

    // While dragging the dock follows the pointer, holding the point it was grabbed by,
    // otherwise it is attached to its edge
    x: {
        if (!parent)
            return 0
        if (d.dragging)
            return d.pointer.x - targetWidth * d.grabRatioX
        if (edge === Qt.LeftEdge)
            return edgeMargin
        if (edge === Qt.RightEdge)
            return parent.width - targetWidth - edgeMargin
        return (parent.width - targetWidth) / 2
    }

    y: {
        if (!parent)
            return 0
        if (d.dragging)
            return d.pointer.y - targetHeight * d.grabRatioY
        if (edge === Qt.TopEdge)
            return edgeMargin
        if (edge === Qt.BottomEdge)
            return parent.height - targetHeight - edgeMargin
        return (parent.height - targetHeight) / 2
    }

    // While dragging the position follows the pointer quickly, after release the dock
    // slowly snaps to its edge. The size always changes slowly.
    Behavior on x { NumberAnimation { duration: d.moveDuration; easing.type: Easing.OutQuart } }
    Behavior on y { NumberAnimation { duration: d.moveDuration; easing.type: Easing.OutQuart } }
    Behavior on width { NumberAnimation { duration: 450; easing.type: Easing.OutQuart } }
    Behavior on height { NumberAnimation { duration: 450; easing.type: Easing.OutQuart } }

    // Grabs the dock, it is declared first so that the dock content lies above it
    MouseArea {
        id: dragArea

        anchors.fill: parent
        preventStealing: true

        onPressed: function (mouse) {
            d.beginDrag(mouse.x / dock.width, mouse.y / dock.height,
                        mapToItem(dock.parent, mouse.x, mouse.y))
        }
        onPositionChanged: function (mouse) {
            d.updatePointer(mapToItem(dock.parent, mouse.x, mouse.y))
        }
        onReleased: d.endDrag()
        onCanceled: d.endDrag()
    }

    // The dock area receives input, the rest of the window lets it through
    Maia.MaskArea {
        anchors.fill: parent
    }

    // Buttons in a row (horizontal dock) or in a column (vertical dock)
    GridLayout {
        id: buttonsLayout

        anchors.centerIn: parent
        flow: dock.vertical ? GridLayout.TopToBottom : GridLayout.LeftToRight
        rowSpacing: dock.spacing
        columnSpacing: dock.spacing

        Repeater {
            model: tasksModel

            // A click starts a pinned application that does not run, or brings the application
            // forward (activateApplication); a middle click opens a new window of it; a right click
            // its menu; dragged along the dock, it is pinned where it is dropped
            delegate: DockButton {
                id: dockButton

                required property var model
                required property int index
                // "firefox.desktop"; "" for an application not known
                readonly property string appId: {
                    const url = String(model.LauncherUrlWithoutIcon || "")
                    return url.startsWith("applications:") ? url.substring(13) : ""
                }
                readonly property bool launcher: model.IsLauncher === true
                // This button stands for a pinned application
                readonly property bool holdsLauncher: launcher || model.HasLauncher === true

                objectName: "dock:" + (appId.length > 0 ? appId : model.display)
                Layout.preferredWidth: dock.buttonSize
                Layout.preferredHeight: dock.buttonSize
                iconSource: model.decoration
                running: !launcher
                active: model.IsActive === true
                edge: dock.edge
                Accessible.name: model.AppName || model.display
                // Where the layout puts it along the dock, and where it was put before (the slide
                // starts there)
                readonly property real laidAt: dock.vertical ? y : x
                property real laidBefore: laidAt
                property bool laidVertical: dock.vertical
                // Set when the row is about to move (d.armSlides): the next change of laidAt
                // slides it there
                property bool slideArmed: false
                // The way still to go to its place (along the dock), shown as a translation:
                // what is left of the drag at the release, the jump of a new place
                property real slideOffset: 0
                // The dropped button stays above the others until it lands
                property bool landing: false
                // The drag's translation along the dock, kept for the release
                property real dragOffset: 0

                z: buttonDrag.active || landing ? 1 : 0
                opacity: buttonDrag.active ? 0.8 : 1
                Behavior on opacity { NumberAnimation { duration: d.slideDuration; easing.type: Easing.OutCubic } }
                transform: Translate {
                    x: dock.vertical ? 0 : (buttonDrag.active ? buttonDrag.activeTranslation.x : 0) + dockButton.slideOffset
                    y: dock.vertical ? (buttonDrag.active ? buttonDrag.activeTranslation.y : 0) + dockButton.slideOffset : 0
                }

                // Slides by `offset` from where it is seen to its place
                function slideBy(offset) {
                    slideOffset += offset
                    slide.restart()
                }

                onLaidAtChanged: {
                    const offset = laidBefore - laidAt
                    laidBefore = laidAt
                    // The dock turned to another edge: a new layout, nothing slides
                    if (laidVertical !== dock.vertical) {
                        laidVertical = dock.vertical
                        slideArmed = false
                        slide.stop()
                        slideOffset = 0
                        return
                    }
                    if (slideArmed && offset !== 0)
                        slideBy(offset)
                }

                NumberAnimation {
                    id: slide

                    target: dockButton
                    property: "slideOffset"
                    to: 0
                    duration: d.slideDuration
                    easing.type: Easing.OutCubic
                    onFinished: {
                        dockButton.slideArmed = false
                        dockButton.landing = false
                    }
                }

                onClicked: {
                    dock.libraryOpen = false
                    if (launcher)
                        dock.launch(appId)
                    else
                        dock.activateApplication(index)
                }

                TapHandler {
                    acceptedButtons: Qt.MiddleButton
                    onTapped: dock.launch(dockButton.appId)
                }

                TapHandler {
                    acceptedButtons: Qt.RightButton
                    onTapped: {
                        if (dockButton.appId.length === 0)
                            return
                        const app = Apps.app(dockButton.appId)
                        dock.openMenu({
                            appId: dockButton.appId,
                            name: app.name || dockButton.model.AppName || dockButton.model.display,
                            iconSource: app.icon || "",
                            windowIds: dockButton.launcher ? [] : dock.windowIdsOf(dockButton.index)
                        }, dockButton)
                    }
                }

                DragHandler {
                    id: buttonDrag

                    enabled: dockButton.appId.length > 0
                    target: null
                    xAxis.enabled: !dock.vertical
                    yAxis.enabled: dock.vertical
                    onActiveChanged: {
                        if (active) {
                            slide.stop()
                            dockButton.slideOffset = 0
                            dockButton.dragOffset = 0
                            d.draggedButton = dockButton
                            d.dragAt = dock.vertical ? dockButton.y + dockButton.height / 2 : dockButton.x + dockButton.width / 2
                            return
                        }
                        const landing = d.dropTarget
                        d.draggedButton = null
                        // Released: from where it was let go to its place (the old one, or the new
                        // one once its row has moved), as the others make room
                        dockButton.landing = true
                        dockButton.slideBy(dockButton.dragOffset)
                        if (landing)
                            dock.pins.pin(dockButton.appId, landing.before)
                    }
                    onActiveTranslationChanged: {
                        if (!active)
                            return
                        dockButton.dragOffset = dock.vertical ? activeTranslation.y : activeTranslation.x
                        d.dragAt = (dock.vertical ? dockButton.y + dockButton.height / 2 : dockButton.x + dockButton.width / 2)
                                   + dockButton.dragOffset
                    }
                }
            }
        }

        DockSeparator {
            visible: tasksModel.count > 0
            Layout.preferredWidth: dock.vertical ? dock.buttonSize : 1
            Layout.preferredHeight: dock.vertical ? 1 : dock.buttonSize
        }

        // Opens and closes the App Library
        DockButton {
            id: libraryButton

            Layout.preferredWidth: dock.buttonSize
            Layout.preferredHeight: dock.buttonSize
            padding: 13
            checked: dock.libraryOpen
            Accessible.name: qsTr("App Library")

            contentItem: AppLibraryGlyph {}

            onClicked: dock.libraryOpen = !dock.libraryOpen
        }
    }

    // The mark of the gap a dragged button lands in
    Rectangle {
        readonly property point at: d.dropTarget ? buttonsLayout.mapToItem(dock, d.dropTarget.at, d.dropTarget.at) : Qt.point(0, 0)
        visible: d.dropTarget !== null
        x: dock.vertical ? (dock.width - width) / 2 : at.x - width / 2
        y: dock.vertical ? at.y - height / 2 : (dock.height - height) / 2
        width: dock.vertical ? dock.buttonSize : 3
        height: dock.vertical ? 3 : dock.buttonSize
        radius: 1.5
        color: Theme.label
        z: 2
    }

    // The menu of an application
    DockMenu {
        id: dockMenu

        pins: dock.pins
        onCloseRequested: windowIds => dock.closeWindows(windowIds)
    }

    // --- Pinned and running applications ---

    // The pinned applications first, then the running ones; one row per application, an
    // application with several windows is a group, its windows are the children of the row
    Windows.TasksModel {
        id: tasksModel

        groupMode: Windows.TasksModel.GroupApplications
        groupInline: false
        sortMode: Windows.TasksModel.SortManual
        launchers: dock.pins

        // A button dropped in a new place: the buttons whose place changes slide there (a moved
        // row keeps its delegate). A button coming or going moves the others at once, as the
        // separator and the App Library button do.
        onRowsAboutToBeMoved: d.armSlides()
    }

    // Through the apps service: the session starts it, with the activation token of the dock's window
    function launch(appId) {
        if (!appId)
            return
        Apps.launch(appId, [], dock.Window.window, error => {
            if (error.length > 0)
                console.warn("[Maia] " + appId + ": " + error)
        })
    }

    // The windows of a row: the window itself, or a group's children
    function windowIdsOf(row) {
        const application = tasksModel.makeModelIndex(row)
        return tasksModel.data(application, Windows.AbstractTasksModel.WinIdList) || []
    }

    // "Close Window" of the menu: the row that has the window (rows may have moved since)
    function closeWindows(windowIds) {
        if (!windowIds || windowIds.length === 0)
            return
        for (let row = 0; row < tasksModel.count; ++row) {
            if (windowIdsOf(row).indexOf(windowIds[0]) >= 0) {
                tasksModel.requestClose(tasksModel.makeModelIndex(row))
                return
            }
        }
    }

    // A click on an application:
    // - one window: brings it to the front, or minimizes it when it is already active
    // - several windows: the first click brings the last used window to the front,
    //   the next clicks (while the application is active) switch to its next window
    function activateApplication(row) {
        const application = tasksModel.makeModelIndex(row)
        const windows = tasksModel.rowCount(application)

        if (windows === 0) {
            if (tasksModel.data(application, Windows.AbstractTasksModel.IsActive))
                tasksModel.requestToggleMinimized(application)
            else
                tasksModel.requestActivate(application)
            return
        }

        let active = -1
        let lastUsed = 0
        let lastUsedTime = 0
        for (let i = 0; i < windows; ++i) {
            const window = tasksModel.index(i, 0, application)
            if (tasksModel.data(window, Windows.AbstractTasksModel.IsActive))
                active = i
            const activated = tasksModel.data(window, Windows.AbstractTasksModel.LastActivated)
            if (activated && activated.getTime() > lastUsedTime) {
                lastUsedTime = activated.getTime()
                lastUsed = i
            }
        }
        const target = active >= 0 ? (active + 1) % windows : lastUsed
        tasksModel.requestActivate(tasksModel.index(target, 0, application))
    }

    // --- Private state ---

    QtObject {
        id: d

        property bool dragging: false
        // Position animation duration, changed before 'dragging' so the release
        // animation always starts with the slow duration
        property int moveDuration: 450
        // Point the dock was grabbed by, relative to its size (0..1)
        property real grabRatioX: 0.5
        property real grabRatioY: 0.5
        // Pointer position in parent coordinates
        property point pointer: Qt.point(0, 0)
        // The active window when an overlay opened (a persistent model index)
        property var windowBeforeOverlay: null

        // A button dragged along the dock: which, its centre along the dock (in buttonsLayout), and
        // where it lands: among the pinned (or right after them) it is pinned before the next
        // pinned button (`before`, "" the end); one not pinned dropped among the running ones
        // stays as it is (null). As the macOS Dock: dropping keeps it, only the menu removes it.
        property Item draggedButton: null
        property real dragAt: 0

        // Buttons moving to a new place along the dock (a drop):
        // decelerating, as the dock's other moves (the Control Center, the App Library), a little
        // longer than a button's own feedback (150 ms) as the way is longer, shorter than the dock
        // snapping to an edge (450 ms)
        readonly property int slideDuration: 300

        // The buttons' places now: the next change slides them from here
        function armSlides() {
            for (const button of buttonsLayout.children) {
                if (button.slideArmed !== undefined)
                    button.slideArmed = true
            }
        }
        readonly property var dropTarget: {
            const dragged = draggedButton
            if (!dragged)
                return null
            const along = b => dock.vertical ? b.y : b.x
            const size = b => dock.vertical ? b.height : b.width
            const list = Array.prototype.filter.call(buttonsLayout.children, b => b !== dragged && typeof b.appId === "string" && b.visible)
                .sort((a, b) => along(a) - along(b))
            const pinnedApp = b => b.appId.length > 0 && dock.pins.ids.includes(b.appId)
            let pinnedEnd = -1
            for (const b of list) {
                if (pinnedApp(b))
                    pinnedEnd = along(b) + size(b)
            }
            if (dragAt > pinnedEnd + dock.spacing + size(dragged) / 2)
                return pinnedApp(dragged) ? { before: "", at: pinnedEnd + dock.spacing / 2 } : null
            const next = list.findIndex(b => along(b) + size(b) / 2 > dragAt)
            let before = ""
            for (let i = Math.max(0, next); next >= 0 && i < list.length; ++i) {
                if (list[i].holdsLauncher && list[i].appId !== dragged.appId) {
                    before = list[i].appId
                    break
                }
            }
            return { before: before, at: next >= 0 ? along(list[next]) - dock.spacing / 2 : pinnedEnd + dock.spacing / 2 }
        }

        function activeWindow() {
            for (let row = 0; row < tasksModel.count; ++row) {
                const application = tasksModel.makeModelIndex(row)
                const windows = tasksModel.rowCount(application)
                if (windows === 0) {
                    if (tasksModel.data(application, Windows.AbstractTasksModel.IsActive))
                        return tasksModel.makePersistentModelIndex(row)
                    continue
                }
                for (let i = 0; i < windows; ++i) {
                    if (tasksModel.data(tasksModel.index(i, 0, application), Windows.AbstractTasksModel.IsActive))
                        return tasksModel.makePersistentModelIndex(row, i)
                }
            }
            return null
        }

        function beginDrag(ratioX, ratioY, position) {
            // The library lies next to the dock, it does not follow it around
            dock.libraryOpen = false
            grabRatioX = ratioX
            grabRatioY = ratioY
            moveDuration = 50
            updatePointer(position)
            dragging = true
        }

        function endDrag() {
            if (!dragging)
                return
            moveDuration = 450
            dragging = false
        }

        function updatePointer(position) {
            const area = dock.parent
            const px = Math.max(0, Math.min(area.width, position.x))
            const py = Math.max(0, Math.min(area.height, position.y))
            pointer = Qt.point(px, py)

            // Pointer position relative to the screen center (-1..1); the screen is divided
            // into four zones by its diagonals, each zone belongs to one edge
            const nx = (px / area.width) * 2 - 1
            const ny = (py / area.height) * 2 - 1
            if (Math.abs(nx) > Math.abs(ny))
                dock.edge = nx > 0 ? Qt.RightEdge : Qt.LeftEdge
            else
                dock.edge = ny > 0 ? Qt.BottomEdge : Qt.TopEdge
        }
    }
}
