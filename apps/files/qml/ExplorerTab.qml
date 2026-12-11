import QtQuick

import Maia.Files

// State of one tab of the File Explorer: the shown location with its history, the view, the
// sorting and the search. This is the face's own state (the user's decision: it stays in QML).
//
// The content and the selection live in the C++ model (FolderModel of Maia.Files), fed by the
// files service: the first batch is shown at once, then the live changes update single rows;
// the selection is kept by the model (by name, so it survives sorting and changes).
// Locations: absolute paths, "start" (the Home page), "computer" (This PC), "trash:" (the
// Recycle Bin).
QtObject {
    id: tab

    property string path: Explorer.startPage
    property var backStack: []
    property var forwardStack: []

    // "details", "large" or "medium" (a new tab: ExplorerSettings.view, FileExplorerWindow.newTab)
    property string viewMode: "details"
    // "name", "modified", "type" or "size" ("deleted" in the Recycle Bin)
    property string sortRole: "name"
    property bool sortAscending: true
    property bool showHidden: false
    // Search in the current folder and below
    property string query: ""

    // The row with the keyboard focus
    property int currentIndex: -1
    // Name of the entry being renamed in place
    property string renaming: ""
    // A path to rename as soon as it is selected (a new folder: the service reports it a moment later)
    property string pendingRename: ""

    readonly property bool isFolder: Explorer.isFolderPath(path)
    readonly property bool inTrash: Explorer.isTrash(path)
    readonly property bool searching: query.length > 0
    // Explorer.revision: the names and icons depend on the data of the service (home, places, drives)
    readonly property string title: searching ? qsTr("Search results") : Explorer.revision >= 0 ? Explorer.displayName(path) : ""
    readonly property string icon: Explorer.revision >= 0 ? Explorer.folderIcon(path) : ""
    readonly property bool canGoBack: backStack.length > 0
    readonly property bool canGoForward: forwardStack.length > 0
    readonly property bool canGoUp: Explorer.revision >= 0 && Explorer.parentLocation(path) !== ""
    // New entries, rename, paste, the Recycle Bin: only in a folder that shows its own content
    readonly property bool canModify: isFolder && !searching && model.error.length === 0
    readonly property int count: model.count

    readonly property FolderModel model: FolderModel {
        // Search on the Home page and This PC looks into the home folder
        // (special pages are passed through: the model shows nothing for them)
        path: tab.isFolder || tab.inTrash ? tab.path : (tab.searching ? Files.homePath : tab.path)
        query: tab.inTrash ? "" : tab.query
        sortRole: tab.sortRole === "modified" ? FolderModel.Modified
                : tab.sortRole === "size" ? FolderModel.Size
                : tab.sortRole === "type" ? FolderModel.Type
                : tab.sortRole === "deleted" ? FolderModel.Deleted
                : FolderModel.Name
        sortAscending: tab.sortAscending
        showHidden: tab.showHidden

        onSelectionChanged: tab.resolvePendingRename()
        onCountChanged: {
            if (tab.currentIndex >= count)
                tab.currentIndex = count - 1
        }
    }

    // The selection (the model's), for menus, the details pane and the status bar
    readonly property int selectedCount: model.selectedCount
    readonly property real selectedSize: model.selectedSize
    readonly property var selectedPaths: model.selectedPaths
    // A real expression on selectedPaths: qmlcachegen drops reads it thinks are dead
    readonly property var selectedEntries: model.selectedPaths.length >= 0 ? model.selectedEntries() : []

    // --- Navigation ---

    function navigate(target) {
        if (!target || target.length === 0)
            return false
        if (target !== path || searching) {
            backStack = backStack.concat([path])
            forwardStack = []
            show(target)
        }
        return true
    }

    function goBack() {
        if (!canGoBack)
            return
        forwardStack = forwardStack.concat([path])
        const target = backStack[backStack.length - 1]
        backStack = backStack.slice(0, -1)
        show(target)
    }

    function goForward() {
        if (!canGoForward)
            return
        backStack = backStack.concat([path])
        const target = forwardStack[forwardStack.length - 1]
        forwardStack = forwardStack.slice(0, -1)
        show(target)
    }

    function goUp() {
        if (canGoUp)
            navigate(Explorer.parentLocation(path))
    }

    function show(target) {
        query = ""
        renaming = ""
        pendingRename = ""
        currentIndex = -1
        path = target
    }

    function reload() {
        model.reload()
    }

    // --- Selection (the model keeps it) ---

    // mode: "single", "toggle" (Ctrl), "range" (Shift) or "rangeAdd" (Ctrl+Shift)
    function select(index, mode) {
        if (index < 0 || index >= model.count)
            return
        model.select(index, mode === "toggle" ? FolderModel.Toggle
                          : mode === "range" ? FolderModel.Extend
                          : mode === "rangeAdd" ? FolderModel.ExtendAdd
                          : FolderModel.Replace)
        currentIndex = index
    }

    function selectAll() {
        model.selectAll()
    }

    function clearSelection() {
        model.clearSelection()
    }

    function invertSelection() {
        model.invertSelection()
    }

    // Selects these paths, now or when the service reports them (a new folder, pasted files)
    function selectPaths(paths, renameFirst) {
        pendingRename = renameFirst && paths.length > 0 ? paths[0] : ""
        model.selectPaths(paths)
        resolvePendingRename()
    }

    function resolvePendingRename() {
        const selected = model.selectedPaths
        if (selected.length > 0) {
            const row = model.indexOfPath(selected[0])
            if (row >= 0 && (pendingRename.length > 0 || currentIndex < 0 || !model.isSelected(currentIndex)))
                currentIndex = row
        }
        if (pendingRename.length === 0 || selected.indexOf(pendingRename) < 0)
            return
        renaming = Files.fileName(pendingRename)
        pendingRename = ""
    }
}
