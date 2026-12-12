pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

import LumenFrontend
import Maia.Apps
import Maia.Files

// A window of Maia Files, the desktop face: Lumen's File Explorer.
//
// The folders come from the files service (Maia.Files: FolderModel, Files) and the applications
// that open files from the apps service (Maia.Apps); nothing here touches the disk. Operations
// (new folder, rename, copy, move, the Recycle Bin) are jobs of the service: the view changes when
// the service reports the change of the folder, the same way as for changes made by other
// programs, and their progress and questions (a name that exists already) show in the window.
//
// It is a normal application window, without the decoration of the compositor: the tab
// strip is the title bar, the edges resize the window.
Window {
    id: explorer

    // Where the first tab starts, and how (from the command line or a second start)
    property string initialPath: Explorer.startPage
    property string initialView: ""
    property string initialSearch: ""
    property bool initialDetails: false
    // Opens a new window (Ctrl+N, a second start); set by Main.qml
    property var openWindow: null

    // --- Tabs ---

    property var tabs: []
    property int currentIndex: 0
    readonly property var currentTab: tabs.length > 0 ? tabs[Math.min(currentIndex, tabs.length - 1)] : null
    // The tab added last (only it animates in the tab strip)
    property var lastAddedTab: null

    // --- State ---

    property bool detailsPaneVisible: false
    // Entries dragged inside the window (onto the Bookmarks)
    readonly property alias folderDrag: folderDragLayer
    readonly property bool maximized: visibility === Window.Maximized || visibility === Window.FullScreen

    width: Math.min(1180, Screen.desktopAvailableWidth - 80)
    height: Math.min(720, Screen.desktopAvailableHeight - 80)
    minimumWidth: 760
    minimumHeight: 480
    visible: true
    color: "transparent"
    flags: Qt.Window | Qt.FramelessWindowHint
    title: currentTab ? currentTab.title + " — " + qsTr("Maia Files") : qsTr("Maia Files")

    Component.onCompleted: {
        newTab(initialPath || Explorer.startPage)
        if (initialView)
            currentTab.viewMode = initialView
        if (initialSearch)
            currentTab.query = initialSearch
        detailsPaneVisible = initialDetails
        Files.refreshRecent(20)
        focusView()
    }

    // The windows of this program (Main.qml) end with their window
    onClosing: destroy()

    onActiveChanged: {
        if (!active) {
            folderDragLayer.cancel()
            menuLayer.hide()
            // The application that opens the file has the keyboard: it is there
            endOpening()
        }
    }

    Component {
        id: tabComponent

        ExplorerTab {}
    }

    // ========================================================================
    // Functions used by the parts of the window
    // ========================================================================

    function newTab(path) {
        // A new tab starts with the view the user chose last (remembered between runs)
        const tab = tabComponent.createObject(explorer, { path: path || Explorer.startPage, viewMode: ExplorerSettings.view })
        lastAddedTab = tab
        tabs = tabs.concat([tab])
        currentIndex = tabs.length - 1
        Qt.callLater(() => lastAddedTab = null)
    }

    function closeTab(index) {
        if (tabs.length <= 1) {
            close()
            return
        }
        const tab = tabs[index]
        const list = tabs.slice()
        list.splice(index, 1)
        if (currentIndex > index || currentIndex === list.length)
            currentIndex = Math.max(0, currentIndex - 1)
        tabs = list
        tab.destroy()
    }

    function toggleMaximized() {
        if (maximized)
            showNormal()
        else
            showMaximized()
    }

    function focusView() {
        fileView.forceActiveFocus()
    }

    function refresh() {
        currentTab.reload()
        Files.refreshDrives()
        Files.refreshRecent(20)
    }

    function itemCount(count) {
        return count === 1 ? qsTr("1 item") : qsTr("%1 items").arg(count)
    }

    function selectedCount(count) {
        return count === 1 ? qsTr("1 item selected") : qsTr("%1 items selected").arg(count)
    }

    function showToast(text) {
        toast.show(text)
    }

    // --- Opening ---
    //
    // Between the double click and the application's window there is up to a few seconds with
    // nothing on the screen. The click is taken at once (under 0.1 s: the entries flash where
    // they are, FileView), and the status bar says what happens and with which application until
    // the application has the keyboard (this window is no longer the active one) or for a few
    // seconds. A failure says so (the dialog of Open with, a message).

    // The entries that are being opened (their paths): they flash once
    signal filesOpening(var paths)
    // "Opening “report.pdf” in Okular…", "" when nothing is being opened
    property string openingText: ""
    property int openingRound: 0

    // appName: the application when it is known (Open with); else the default of the type, asked
    function startOpening(entries, appName) {
        filesOpening(entries.map(entry => entry.path))
        const round = ++openingRound
        const name = entries.length === 1 ? entries[0].name : ""
        openingText = entries.length > 1 ? qsTr("Opening %1 files…").arg(entries.length)
                    : appName ? qsTr("Opening “%1” in %2…").arg(name).arg(appName)
                    : qsTr("Opening “%1”…").arg(name)
        openingTimer.restart()
        if (entries.length === 1 && !appName && entries[0].mimeType) {
            Apps.appsFor(entries[0].mimeType, defaultApp => {
                const app = Apps.app(defaultApp)
                if (round === openingRound && openingText.length > 0 && app.name)
                    openingText = qsTr("Opening “%1” in %2…").arg(name).arg(app.name)
            })
        }
    }

    function endOpening() {
        openingTimer.stop()
        openingText = ""
    }

    Timer {
        id: openingTimer

        interval: 6000
        onTriggered: explorer.endOpening()
    }

    function openEntry(entry, inNewTab) {
        if (!entry)
            return
        if (entry.trashId) {
            // Files in the Recycle Bin are restored first, not opened
            detailsPaneVisible = true
            return
        }
        if (entry.isDir) {
            if (inNewTab)
                newTab(entry.path)
            else
                currentTab.navigate(entry.path)
            return
        }
        startOpening([entry])
        Apps.open([entry.path], explorer, error => {
            if (error.length > 0) {
                endOpening()
                openWithDialog.ask(entry, error)
            }
        })
    }

    function openSelection(inNewTab) {
        const entries = currentTab.selectedEntries
        if (entries.length === 1) {
            openEntry(entries[0], inNewTab)
            return
        }
        entries.filter(entry => entry.isDir).forEach(entry => openEntry(entry, true))
        const files = entries.filter(entry => !entry.isDir && !entry.trashId)
        if (files.length > 0) {
            startOpening(files)
            Apps.open(files.map(entry => entry.path), explorer, error => {
                if (error.length > 0) {
                    endOpening()
                    showToast(error)
                }
            })
        }
    }

    // "Open with": the applications of the entry's type, the default first (asked from the
    // apps service, the menu opens when they arrive)
    function popupOpenWith(entry, x, y) {
        Apps.appsFor(entry.mimeType, (defaultApp, apps) => {
            const items = apps.slice(0, 12).map(app => ({
                text: app.id === defaultApp ? qsTr("%1 (default)").arg(app.name) : app.name,
                // Through the program's icon provider, like every theme icon here (FileIcon)
                appIcon: "image://icon/" + (app.icon || "application-x-executable") + (Explorer.darkIcons ? "?dark" : "?light"),
                action: () => {
                    startOpening([entry], app.name)
                    Apps.launch(app.id, [entry.path], explorer, error => {
                        if (error.length > 0) {
                            endOpening()
                            showToast(error)
                        }
                    })
                }
            }))
            if (items.length > 0)
                items.push(separator)
            items.push({ text: qsTr("Choose another app…"), icon: "document-open-symbolic", action: () => openWithDialog.ask(entry, "") })
            popupMenu(items, x, y)
        })
    }

    // Shows the folder of an entry (search results, Recent) with the entry selected
    function openLocation(entry) {
        const tab = currentTab
        if (tab.navigate(entry.location))
            tab.selectPaths([entry.path], false)
    }

    function openTerminal(folder) {
        Apps.openTerminal(folder, explorer, error => { if (error.length > 0) showToast(error) })
    }

    // --- Changes: jobs of the files service ---

    function newFolder() {
        const tab = currentTab
        if (!tab.canModify)
            return
        const folder = tab.path
        Files.createFolder(folder, qsTr("New folder"), (name, error) => {
            if (error.length > 0) {
                showToast(error)
                return
            }
            // Selected and renamed when the service reports the new entry
            if (tab.path === folder)
                tab.selectPaths([Files.joinPath(folder, name)], true)
        })
    }

    function renameSelection() {
        const tab = currentTab
        if (tab.canModify && tab.selectedCount === 1)
            tab.renaming = tab.selectedEntries[0].name
    }

    function finishRename(oldName, newName) {
        const tab = currentTab
        if (tab.renaming !== oldName)
            return
        tab.renaming = ""
        const name = newName.trim()
        if (name === oldName || name.length === 0)
            return
        const folder = tab.path
        Files.rename(folder, oldName, name, error => {
            if (error.length > 0) {
                showToast(error)
                return
            }
            if (tab.path === folder)
                tab.selectPaths([Files.joinPath(folder, name)], false)
        })
    }

    function copySelection(cut) {
        const tab = currentTab
        if (tab.selectedCount === 0 || (cut && !tab.canModify) || tab.inTrash)
            return
        const paths = tab.selectedPaths
        Explorer.copyToClipboard(paths, cut)
        const count = paths.length
        showToast(cut ? (count === 1 ? qsTr("Cut 1 item") : qsTr("Cut %1 items").arg(count))
                      : (count === 1 ? qsTr("Copied 1 item") : qsTr("Copied %1 items").arg(count)))
    }

    readonly property bool canPaste: Explorer.clipboardPaths.length > 0 && currentTab !== null && currentTab.canModify

    function paste() {
        const tab = currentTab
        if (!canPaste)
            return
        const paths = Explorer.clipboardPaths
        const cut = Explorer.clipboardCut
        // Cut files move once
        if (cut)
            Explorer.clearClipboard()
        const job = cut ? Files.move(paths, tab.path) : Files.copy(paths, tab.path)
        followJob(job, tab)
    }

    // Copies or moves dropped files here (Ctrl: copy, else move on the same drive)
    function transfer(paths, folder, move) {
        followJob(move ? Files.move(paths, folder) : Files.copy(paths, folder), currentTab)
    }

    // The end of a job: its new items selected, its failure told
    function followJob(job, tab) {
        const folder = tab.path
        job.finished.connect(() => {
            if (job.ok) {
                if (job.created.length > 0 && tab.path === folder)
                    tab.selectPaths(job.created, false)
            } else if (!job.cancelled) {
                showToast(job.message)
            }
        })
    }

    function deleteSelection() {
        const tab = currentTab
        if (tab.selectedCount === 0)
            return
        if (tab.inTrash) {
            purgeDialog.ask(tab.model.selectedTrashIds())
            return
        }
        if (!tab.canModify)
            return
        const paths = tab.selectedPaths
        const count = paths.length
        tab.clearSelection()
        const job = Files.trash(paths)
        job.finished.connect(() => {
            if (job.ok)
                showToast(count === 1 ? qsTr("Moved 1 item to the Recycle Bin") : qsTr("Moved %1 items to the Recycle Bin").arg(count))
            else
                showToast(job.message)
        })
    }

    function restoreSelection() {
        const tab = currentTab
        if (!tab.inTrash || tab.selectedCount === 0)
            return
        const job = Files.restore(tab.model.selectedTrashIds())
        job.finished.connect(() => {
            if (job.ok)
                showToast(job.created.length === 1 ? qsTr("Restored 1 item") : qsTr("Restored %1 items").arg(job.created.length))
            else
                showToast(job.message)
        })
    }

    function emptyTrash() {
        purgeDialog.ask([])
    }

    // --- View ---

    function sortBy(role) {
        const tab = currentTab
        if (tab.sortRole === role) {
            tab.sortAscending = !tab.sortAscending
        } else {
            tab.sortRole = role
            tab.sortAscending = role === "name" || role === "type"
        }
    }

    // The user's choice: this tab's view, and the one new tabs start with, now and in the next runs.
    // A view from the command line is for its window only (Component.onCompleted).
    function setView(mode) {
        currentTab.viewMode = mode
        ExplorerSettings.view = mode
    }

    // ========================================================================
    // Menus: lists of { text, icon, shortcut, enabled, checked, action } or { separator }
    // ========================================================================

    readonly property var separator: ({ separator: true })

    // A text field has the keyboard (the address, the search, a rename, a dialog's field)
    readonly property bool typing: activeFocusItem !== null
                                   && (activeFocusItem instanceof TextInput || activeFocusItem instanceof TextEdit)

    // The menu of a text field (TextInput, TextField), as every text field of a desktop has it
    function textMenu(field) {
        const selected = field.selectedText.length > 0
        const editable = !field.readOnly
        return [
            { text: qsTr("Undo"), icon: "edit-undo-symbolic", shortcut: "Ctrl+Z", enabled: editable && field.canUndo, action: () => field.undo() },
            separator,
            { text: qsTr("Cut"), icon: "edit-cut-symbolic", shortcut: "Ctrl+X", enabled: editable && selected, action: () => field.cut() },
            { text: qsTr("Copy"), icon: "edit-copy-symbolic", shortcut: "Ctrl+C", enabled: selected, action: () => field.copy() },
            { text: qsTr("Paste"), icon: "edit-paste-symbolic", shortcut: "Ctrl+V", enabled: editable && field.canPaste, action: () => field.paste() },
            { text: qsTr("Delete"), icon: "edit-delete-symbolic", enabled: editable && selected,
              action: () => field.remove(field.selectionStart, field.selectionEnd) },
            separator,
            { text: qsTr("Select all"), icon: "edit-select-all-symbolic", shortcut: "Ctrl+A", enabled: field.text.length > 0,
              action: () => field.selectAll() }
        ]
    }

    // x, y: in the field
    function popupTextMenu(field, x, y) {
        const position = field.mapToItem(null, x, y)
        popupMenu(textMenu(field), position.x, position.y)
    }

    function newMenu() {
        return [
            { text: qsTr("Folder"), icon: "folder-new-symbolic", shortcut: "Ctrl+Shift+N", action: () => newFolder() },
            separator,
            { text: qsTr("Text document"), icon: "document-new-symbolic", enabled: false }
        ]
    }

    function sortMenu() {
        const tab = currentTab
        const item = (text, role) => ({ text: text, checked: tab.sortRole === role, action: () => {
            tab.sortRole = role
        } })
        const roles = [
            item(qsTr("Name"), "name"),
            item(qsTr("Date modified"), "modified"),
            item(qsTr("Type"), "type"),
            item(qsTr("Size"), "size")
        ]
        if (tab.inTrash)
            roles.push(item(qsTr("Date deleted"), "deleted"))
        return roles.concat([
            separator,
            { text: qsTr("Ascending"), checked: tab.sortAscending, action: () => tab.sortAscending = true },
            { text: qsTr("Descending"), checked: !tab.sortAscending, action: () => tab.sortAscending = false }
        ])
    }

    function viewItems() {
        const tab = currentTab
        return [
            { text: qsTr("Large icons"), checked: tab.viewMode === "large", shortcut: "Ctrl+Shift+2", action: () => setView("large") },
            { text: qsTr("Medium icons"), checked: tab.viewMode === "medium", shortcut: "Ctrl+Shift+3", action: () => setView("medium") },
            { text: qsTr("Details"), checked: tab.viewMode === "details", shortcut: "Ctrl+Shift+6", action: () => setView("details") }
        ]
    }

    function viewMenu() {
        return viewItems().concat([
            separator,
            { text: qsTr("Hidden items"), checked: currentTab.showHidden, shortcut: "Ctrl+H",
              action: () => currentTab.showHidden = !currentTab.showHidden },
            { text: qsTr("Details pane"), checked: detailsPaneVisible, shortcut: "Alt+Shift+P",
              action: () => detailsPaneVisible = !detailsPaneVisible },
            separator,
            { text: qsTr("Dark mode"), checked: Theme.dark, shortcut: "Ctrl+Shift+D",
              action: () => Theme.setDark(!Theme.dark) }
        ])
    }

    function moreMenu() {
        const tab = currentTab
        return [
            { text: qsTr("Select all"), icon: "edit-select-all-symbolic", shortcut: "Ctrl+A", enabled: tab.count > 0, action: () => tab.selectAll() },
            { text: qsTr("Select none"), icon: "edit-select-none-symbolic", enabled: tab.selectedCount > 0, action: () => tab.clearSelection() },
            { text: qsTr("Invert selection"), icon: "edit-select-invert-symbolic", enabled: tab.count > 0, action: () => tab.invertSelection() },
            separator,
            { text: qsTr("Options"), icon: "configure-symbolic", enabled: false }
        ]
    }

    // Menu of the selected items
    function itemMenu() {
        const tab = currentTab
        const entries = tab.selectedEntries
        const single = entries.length === 1
        const folder = single && entries[0].isDir
        if (tab.inTrash) {
            return [
                { text: qsTr("Restore"), icon: "edit-undo-symbolic", action: () => restoreSelection() },
                separator,
                { text: qsTr("Delete permanently"), icon: "edit-delete-symbolic", shortcut: "Delete", action: () => deleteSelection() },
                separator,
                { text: qsTr("Properties"), icon: "document-properties-symbolic", shortcut: "Alt+Enter", action: () => detailsPaneVisible = true }
            ]
        }
        const items = [
            { text: qsTr("Open"), icon: "document-open-symbolic", shortcut: "Enter", action: () => openSelection(false) }
        ]
        if (folder)
            items.push({ text: qsTr("Open in new tab"), icon: "tab-new-symbolic", action: () => openSelection(true) },
                       { text: qsTr("Open in new window"), icon: "window-new-symbolic", action: () => explorer.openWindow(entries[0].path) })
        if (single && !folder) {
            const entry = entries[0]
            items.push({ text: qsTr("Open with"), icon: "document-open-symbolic", hasSubmenu: true,
                         action: () => popupOpenWith(entry, menuLayer.menuX, menuLayer.menuY) })
        }
        if (tab.searching && single)
            items.push({ text: qsTr("Open file location"), icon: "folder-open-symbolic", action: () => openLocation(entries[0]) })
        if (folder)
            items.push(...bookmarkItems(entries[0].path))
        items.push(separator,
            { text: qsTr("Cut"), icon: "edit-cut-symbolic", shortcut: "Ctrl+X", enabled: tab.canModify, action: () => copySelection(true) },
            { text: qsTr("Copy"), icon: "edit-copy-symbolic", shortcut: "Ctrl+C", action: () => copySelection(false) },
            { text: qsTr("Rename"), icon: "edit-rename-symbolic", shortcut: "F2", enabled: single && tab.canModify && entries[0].canWrite,
              action: () => renameSelection() },
            { text: qsTr("Move to the Recycle Bin"), icon: "edit-delete-symbolic",
              shortcut: "Delete", enabled: tab.canModify, action: () => deleteSelection() },
            separator,
            { text: qsTr("Open in Terminal"), icon: "utilities-terminal-symbolic", enabled: folder,
              action: () => openTerminal(entries[0].path) },
            { text: qsTr("Properties"), icon: "document-properties-symbolic", shortcut: "Alt+Enter", action: () => detailsPaneVisible = true })
        return items
    }

    // Menu of the free space in a folder
    function folderMenu() {
        const tab = currentTab
        if (tab.inTrash) {
            return viewItems().concat([
                separator,
                { text: qsTr("Empty Recycle Bin"), icon: "trash-empty-symbolic", enabled: tab.count > 0, action: () => emptyTrash() },
                { text: qsTr("Refresh"), icon: "view-refresh-symbolic", shortcut: "F5", action: () => refresh() },
                { text: qsTr("Select all"), icon: "edit-select-all-symbolic", shortcut: "Ctrl+A", enabled: tab.count > 0, action: () => tab.selectAll() }
            ])
        }
        return viewItems().concat([
            separator,
            { text: qsTr("New folder"), icon: "folder-new-symbolic", shortcut: "Ctrl+Shift+N", enabled: tab.canModify, action: () => newFolder() },
            separator,
            { text: qsTr("Paste"), icon: "edit-paste-symbolic", shortcut: "Ctrl+V", enabled: canPaste, action: () => paste() },
            { text: qsTr("Refresh"), icon: "view-refresh-symbolic", shortcut: "F5", action: () => refresh() },
            { text: qsTr("Select all"), icon: "edit-select-all-symbolic", shortcut: "Ctrl+A", enabled: tab.count > 0, action: () => tab.selectAll() },
            separator,
            ...bookmarkItems(tab.path),
            { text: qsTr("Open in Terminal"), icon: "utilities-terminal-symbolic", enabled: tab.isFolder, action: () => openTerminal(tab.path) },
            { text: qsTr("Properties"), icon: "document-properties-symbolic", action: () => { tab.clearSelection(); detailsPaneVisible = true } }
        ])
    }

    // --- Bookmarks and places of the navigation pane ---

    // Pin, unpin, label (a bookmark), hide (a standard place); [] for what is neither a folder nor
    // a place
    function bookmarkItems(path) {
        if (!Explorer.isFolderPath(path) || path === Files.homePath || path === "/")
            return []
        const bookmark = Files.bookmarkOf(path)
        if (bookmark.id) {
            return [
                { text: qsTr("Change label…"), icon: "edit-rename-symbolic", action: () => labelDialog.ask(bookmark) },
                { text: qsTr("Remove from Bookmarks"), icon: "pin-symbolic",
                  action: () => Files.removeBookmark(bookmark.id, error => { if (error.length > 0) showToast(error) }) }
            ]
        }
        const place = Files.places.find(place => place.path === path)
        if (place) {
            const hidden = place.hidden
            return [{ text: hidden ? qsTr("Show in Places") : qsTr("Hide from Places"),
                      icon: hidden ? "view-visible-symbolic" : "view-hidden-symbolic",
                      action: () => Files.setPlaceHidden(path, !hidden, error => { if (error.length > 0) showToast(error) }) }]
        }
        return [{ text: qsTr("Pin to Bookmarks"), icon: "pin-symbolic",
                  action: () => Files.addBookmark(path, "", "", error => { if (error.length > 0) showToast(error) }) }]
    }

    // Menu of a place (navigation pane, Quick access, drives); bookmark: its entry, or null
    function placeMenu(path, bookmark) {
        const items = [
            { text: qsTr("Open"), icon: "document-open-symbolic", action: () => currentTab.navigate(path) },
            { text: qsTr("Open in new tab"), icon: "tab-new-symbolic", action: () => newTab(path) },
            { text: qsTr("Open in new window"), icon: "window-new-symbolic", action: () => explorer.openWindow(path) }
        ]
        if (Explorer.isTrash(path))
            return items.concat([separator, { text: qsTr("Empty Recycle Bin"), icon: "trash-empty-symbolic", action: () => emptyTrash() }])
        const pinning = bookmarkItems(path)
        return items.concat(pinning.length > 0 ? [separator].concat(pinning) : [], [
            separator,
            { text: qsTr("Properties"), icon: "document-properties-symbolic", action: () => {
                currentTab.navigate(path)
                detailsPaneVisible = true
            } }
        ])
    }

    // Menu of a file in the Recent list of the Home page
    function recentMenu(entry) {
        return [
            { text: qsTr("Open"), icon: "document-open-symbolic", action: () => openEntry(entry, false) },
            { text: qsTr("Open file location"), icon: "folder-open-symbolic", action: () => openLocation(entry) },
            separator,
            { text: qsTr("Open with"), icon: "document-open-symbolic", hasSubmenu: true,
              action: () => popupOpenWith(entry, menuLayer.menuX, menuLayer.menuY) }
        ]
    }

    // Subfolders of a breadcrumb segment: asked from the service, the menu opens when they arrive
    function popupSubfolders(path, item) {
        if (path === Explorer.computerPage) {
            const drives = [{ text: Explorer.displayName("/"), icon: "folder-symbolic", action: () => currentTab.navigate("/") }]
            for (const drive of Files.drives) {
                if (drive.mountPoint !== "/")
                    drives.push({ text: drive.name + " (" + drive.mountPoint + ")", icon: "folder-symbolic",
                                  action: () => currentTab.navigate(drive.mountPoint) })
            }
            popupMenuBelow(drives, item)
            return
        }
        if (!Explorer.isFolderPath(path)) {
            popupMenuBelow(Explorer.quickAccess.map(place => ({
                text: Explorer.displayName(place), icon: "folder-symbolic", action: () => currentTab.navigate(place)
            })), item)
            return
        }
        subfolders.anchorItem = item
        if (subfolders.path === path)
            subfolders.reload()
        else
            subfolders.path = path
    }

    FolderModel {
        id: subfolders

        property Item anchorItem: null

        onLoadingChanged: {
            if (loading || !anchorItem)
                return
            const folder = path
            // Folders come first in the model
            const items = []
            for (let row = 0; row < subfolders.count && items.length < 40; ++row) {
                const entry = subfolders.get(row)
                if (!entry.isDir)
                    break
                items.push({ text: entry.name, icon: "folder-symbolic", action: () => explorer.currentTab.navigate(entry.path) })
            }
            explorer.popupMenuBelow(items.length > 0 ? items : [{ text: qsTr("No subfolders"), enabled: false }], anchorItem)
            anchorItem = null
            // The menu has a copy, the subscription is not needed any more
            Qt.callLater(() => { if (subfolders.path === folder) subfolders.path = "" })
        }
    }

    function popupMenu(items, x, y) {
        menuLayer.show(items, x, y)
    }

    function popupMenuBelow(items, item) {
        const position = item.mapToItem(null, 0, item.height + 2)
        popupMenu(items, position.x, position.y)
    }

    // ========================================================================
    // Keyboard shortcuts
    // ========================================================================

    Shortcut { sequence: "Ctrl+T"; onActivated: explorer.newTab(Explorer.startPage) }
    Shortcut { sequence: "Ctrl+N"; onActivated: explorer.openWindow(explorer.currentTab.path) }
    Shortcut { sequence: "Ctrl+W"; onActivated: explorer.closeTab(explorer.currentIndex) }
    Shortcut { sequences: ["Ctrl+Tab"]; onActivated: explorer.currentIndex = (explorer.currentIndex + 1) % explorer.tabs.length }
    Shortcut { sequences: ["Ctrl+Shift+Tab", "Ctrl+Backtab"]; onActivated: explorer.currentIndex = (explorer.currentIndex + explorer.tabs.length - 1) % explorer.tabs.length }
    // The shortcuts of files and of the view are not the text fields': while one has the focus
    // (the address, the search, a rename), Ctrl+C, Ctrl+V, Delete, Backspace… edit its text
    Shortcut { sequence: "Alt+Left"; onActivated: explorer.currentTab.goBack() }
    Shortcut { sequence: "Backspace"; enabled: !explorer.typing; onActivated: explorer.currentTab.goBack() }
    Shortcut { sequence: "Alt+Right"; onActivated: explorer.currentTab.goForward() }
    Shortcut { sequence: "Alt+Up"; onActivated: explorer.currentTab.goUp() }
    Shortcut { sequences: ["F5", "Ctrl+R"]; onActivated: explorer.refresh() }
    Shortcut { sequences: ["Ctrl+L", "Alt+D", "F4"]; onActivated: navigationBar.editAddress() }
    Shortcut { sequences: ["Ctrl+F", "Ctrl+E", "F3"]; onActivated: navigationBar.focusSearch() }
    Shortcut { sequence: "Ctrl+Shift+N"; onActivated: explorer.newFolder() }
    Shortcut { sequence: "Ctrl+Shift+D"; onActivated: Theme.setDark(!Theme.dark) }
    Shortcut { sequence: "Ctrl+H"; onActivated: explorer.currentTab.showHidden = !explorer.currentTab.showHidden }
    Shortcut { sequence: "Ctrl+A"; enabled: !explorer.typing; onActivated: explorer.currentTab.selectAll() }
    Shortcut { sequence: "Ctrl+C"; enabled: !explorer.typing; onActivated: explorer.copySelection(false) }
    Shortcut { sequence: "Ctrl+X"; enabled: !explorer.typing; onActivated: explorer.copySelection(true) }
    Shortcut { sequence: "Ctrl+V"; enabled: !explorer.typing; onActivated: explorer.paste() }
    Shortcut { sequence: "Delete"; enabled: !explorer.typing; onActivated: explorer.deleteSelection() }
    Shortcut { sequence: "Shift+Delete"; enabled: !explorer.typing; onActivated: explorer.deleteSelection() }
    Shortcut { sequence: "F2"; enabled: !explorer.typing; onActivated: explorer.renameSelection() }
    Shortcut { sequence: "Alt+Return"; onActivated: explorer.detailsPaneVisible = true }
    Shortcut { sequence: "Alt+Shift+P"; onActivated: explorer.detailsPaneVisible = !explorer.detailsPaneVisible }
    Shortcut { sequence: "Ctrl+Shift+2"; onActivated: explorer.setView("large") }
    Shortcut { sequence: "Ctrl+Shift+3"; onActivated: explorer.setView("medium") }
    Shortcut { sequence: "Ctrl+Shift+6"; onActivated: explorer.setView("details") }
    Shortcut {
        sequence: "Escape"
        // Text fields (address, search, rename) handle Escape themselves
        enabled: menuLayer.open || folderDragLayer.active || fileView.activeFocus
        onActivated: {
            // A drag stops where it began (the release then does nothing)
            if (folderDragLayer.active)
                folderDragLayer.cancel()
            else if (menuLayer.open)
                menuLayer.hide()
            else
                explorer.currentTab.clearSelection()
        }
    }

    // ========================================================================
    // Layout
    // ========================================================================

    readonly property int cornerRadius: maximized ? 0 : Theme.radiusMedium

    Rectangle {
        id: frame

        anchors.fill: parent
        radius: explorer.cornerRadius
        color: Theme.windowChrome


        Behavior on color { ColorAnimation { duration: Theme.durationNormal } }

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: explorer.maximized ? 0 : 1
            spacing: 0

            TabStrip {
                Layout.fillWidth: true
                Layout.preferredHeight: implicitHeight
                explorer: explorer
            }

            // Toolbars and content, below the tabs
            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
                color: Theme.windowToolbar
                bottomLeftRadius: Math.max(0, explorer.cornerRadius - 1)
                bottomRightRadius: Math.max(0, explorer.cornerRadius - 1)

                ColumnLayout {
                    anchors.fill: parent
                    spacing: 0

                    NavigationBar {
                        id: navigationBar

                        Layout.fillWidth: true
                        Layout.preferredHeight: implicitHeight
                        explorer: explorer
                    }

                    CommandBar {
                        Layout.fillWidth: true
                        Layout.preferredHeight: implicitHeight
                        explorer: explorer
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 1
                        color: Theme.divider
                    }

                    // Shown while the file service is not reachable (it reconnects every second)
                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: Files.connected ? 0 : 34
                        visible: Layout.preferredHeight > 0
                        clip: true
                        color: Qt.rgba(Theme.closeHover.r, Theme.closeHover.g, Theme.closeHover.b, 0.18)

                        Behavior on Layout.preferredHeight { NumberAnimation { duration: Theme.durationNormal; easing.type: Theme.easingStandard } }

                        LText {
                            anchors.left: parent.left
                            anchors.leftMargin: Theme.spacingL
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            text: qsTr("The files service is not running. Waiting for it…")
                            font.pixelSize: Theme.fontCaption + 1
                        }
                    }

                    // Content area
                    Rectangle {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        color: Theme.windowContent
                        bottomLeftRadius: Math.max(0, explorer.cornerRadius - 1)
                        bottomRightRadius: Math.max(0, explorer.cornerRadius - 1)

                        ColumnLayout {
                            anchors.fill: parent
                            spacing: 0

                            RowLayout {
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                spacing: 0

                                Sidebar {
                                    Layout.preferredWidth: 232
                                    Layout.fillHeight: true
                                    explorer: explorer
                                }

                                Rectangle {
                                    Layout.preferredWidth: 1
                                    Layout.fillHeight: true
                                    color: Theme.divider
                                }

                                FileView {
                                    id: fileView

                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    explorer: explorer
                                    focus: true
                                }

                                DetailsPane {
                                    Layout.preferredWidth: explorer.detailsPaneVisible ? 300 : 0
                                    Layout.fillHeight: true
                                    visible: Layout.preferredWidth > 0
                                    explorer: explorer

                                    Behavior on Layout.preferredWidth {
                                        NumberAnimation { duration: Theme.durationNormal; easing.type: Theme.easingStandard }
                                    }
                                }
                            }

                            Rectangle {
                                Layout.fillWidth: true
                                Layout.preferredHeight: 1
                                color: Theme.divider
                            }

                            StatusBar {
                                Layout.fillWidth: true
                                Layout.preferredHeight: implicitHeight
                                explorer: explorer
                            }
                        }
                    }
                }
            }
        }

        // Hairline border of the window, above the content
        Rectangle {
            anchors.fill: parent
            radius: explorer.cornerRadius
            color: "transparent"
            border.width: explorer.maximized ? 0 : 1
            border.color: Theme.stroke
        }
    }

    // Back / forward buttons of the mouse, anywhere in the window. Only these buttons are
    // accepted, other clicks and the hover go through to the items below.
    MouseArea {
        anchors.fill: parent
        z: 60
        acceptedButtons: Qt.BackButton | Qt.ForwardButton
        onPressed: mouse => {
            menuLayer.hide()
            if (mouse.button === Qt.BackButton)
                explorer.currentTab.goBack()
            else
                explorer.currentTab.goForward()
        }
    }

    // --- Resizing by the edges and corners ---

    ResizeArea { edges: Qt.LeftEdge; x: 0; y: 12; width: 5; height: explorer.height - 24 }
    ResizeArea { edges: Qt.RightEdge; x: explorer.width - 5; y: 12; width: 5; height: explorer.height - 24 }
    ResizeArea { edges: Qt.TopEdge; x: 12; y: 0; width: explorer.width - 24; height: 4 }
    ResizeArea { edges: Qt.BottomEdge; x: 12; y: explorer.height - 5; width: explorer.width - 24; height: 5 }
    ResizeArea { edges: Qt.TopEdge | Qt.LeftEdge; x: 0; y: 0; width: 12; height: 12 }
    ResizeArea { edges: Qt.TopEdge | Qt.RightEdge; x: explorer.width - 12; y: 0; width: 12; height: 12 }
    ResizeArea { edges: Qt.BottomEdge | Qt.LeftEdge; x: 0; y: explorer.height - 12; width: 12; height: 12 }
    ResizeArea { edges: Qt.BottomEdge | Qt.RightEdge; x: explorer.width - 12; y: explorer.height - 12; width: 12; height: 12 }

    component ResizeArea: Item {
        id: resizeArea

        property int edges

        visible: !explorer.maximized
        z: 50

        HoverHandler {
            cursorShape: resizeArea.edges === Qt.LeftEdge || resizeArea.edges === Qt.RightEdge ? Qt.SizeHorCursor
                       : resizeArea.edges === Qt.TopEdge || resizeArea.edges === Qt.BottomEdge ? Qt.SizeVerCursor
                       : resizeArea.edges === (Qt.TopEdge | Qt.LeftEdge) || resizeArea.edges === (Qt.BottomEdge | Qt.RightEdge)
                         ? Qt.SizeFDiagCursor : Qt.SizeBDiagCursor
        }

        DragHandler {
            target: null
            grabPermissions: PointerHandler.CanTakeOverFromAnything
            onActiveChanged: {
                if (active)
                    explorer.startSystemResize(resizeArea.edges)
            }
        }
    }

    FolderDrag {
        id: folderDragLayer
    }

    // --- Menus ---

    Item {
        id: menuLayer

        property var items: []
        property real menuX: 0
        property real menuY: 0
        readonly property bool open: menu.open

        function show(list, x, y) {
            items = list
            menuX = x
            menuY = y
            if (menu.open)
                menu.replay()
            else
                menu.open = true
        }

        function hide() {
            menu.open = false
        }

        // Always visible: the menu controls its own visibility, the area below catches
        // clicks only while the menu is open
        anchors.fill: parent
        z: 100

        // A click outside closes the menu
        MouseArea {
            anchors.fill: parent
            enabled: menu.open
            acceptedButtons: Qt.AllButtons
            onPressed: menuLayer.hide()
        }

        LMenu {
            id: menu

            readonly property bool openUp: menuLayer.menuY + height > menuLayer.height - 8

            implicitWidth: 280
            openUpwards: openUp
            x: Math.max(8, Math.min(menuLayer.menuX, menuLayer.width - width - 8))
            y: openUp ? Math.max(8, menuLayer.menuY - height) : menuLayer.menuY

            Repeater {
                model: menuLayer.items

                delegate: Item {
                    id: menuEntry

                    required property var modelData
                    readonly property bool isSeparator: modelData.separator === true
                    readonly property bool checkable: modelData.checked !== undefined

                    width: menu.width
                    height: isSeparator ? separatorItem.implicitHeight : menuItem.implicitHeight

                    LMenuSeparator {
                        id: separatorItem

                        width: parent.width
                        visible: menuEntry.isSeparator
                    }

                    LMenuItem {
                        id: menuItem

                        width: parent.width
                        visible: !menuEntry.isSeparator
                        text: menuEntry.modelData.text || ""
                        shortcut: menuEntry.modelData.shortcut || ""
                        iconName: menuEntry.checkable ? (menuEntry.modelData.checked ? "checkmark-symbolic" : "")
                                                      : (menuEntry.modelData.icon || "")
                        // An application's own icon (Open with)
                        iconSource: menuEntry.modelData.appIcon || ""
                        hasSubmenu: menuEntry.modelData.hasSubmenu === true
                        iconColor: menuEntry.checkable ? Theme.accent : Theme.textPrimary
                        enabled: menuEntry.modelData.enabled !== false
                        onClicked: {
                            menuLayer.hide()
                            if (menuEntry.modelData.action)
                                menuEntry.modelData.action()
                        }
                    }
                }
            }
        }
    }

    // The icons of the theme follow Lumen's light / dark (IconProvider, the prototype's rule)
    Binding {
        target: Explorer
        property: "darkIcons"
        value: Theme.dark
    }

    // --- Questions ---

    // A job asks: a name exists already where an item goes
    ConflictDialog {
        id: conflictDialog

        anchors.fill: parent
        z: 95
        job: {
            for (const job of Files.jobs) {
                if (job.conflictPending)
                    return job
            }
            return null
        }
    }

    // Deleting from the Recycle Bin cannot be undone: asked first (ids [] = empty it)
    ConfirmDialog {
        id: purgeDialog

        property var ids: []

        function ask(list) {
            ids = list
            title = list.length === 0 ? qsTr("Empty the Recycle Bin?")
                  : list.length === 1 ? qsTr("Delete this item permanently?")
                  : qsTr("Delete these %1 items permanently?").arg(list.length)
            text = qsTr("This cannot be undone.")
            acceptText = list.length === 0 ? qsTr("Empty Recycle Bin") : qsTr("Delete")
            open = true
        }

        anchors.fill: parent
        z: 95
        onAccepted: {
            const job = ids.length === 0 ? Files.emptyTrash() : Files.purge(ids)
            job.finished.connect(() => { if (!job.ok) explorer.showToast(job.message) })
        }
    }

    // A bookmark's own label (the folder's name by default), as Dolphin has it
    LabelDialog {
        id: labelDialog

        explorer: explorer
        anchors.fill: parent
        z: 95
        onAccepted: (bookmark, label) => Files.renameBookmark(bookmark.id, label, error => {
            if (error.length > 0)
                explorer.showToast(error)
        })
    }

    // "Choose another app": every application, the ones for the type first, and the choice of a
    // default for the type
    OpenWithDialog {
        id: openWithDialog

        anchors.fill: parent
        z: 95
        window: explorer
        onLaunching: (entry, appName) => explorer.startOpening([entry], appName)
        onFailed: message => {
            explorer.endOpening()
            explorer.showToast(message)
        }
    }

    // --- Short messages (copied, moved to the Recycle Bin, ...) ---

    Item {
        id: toast

        property string text

        function show(message) {
            text = message
            hideAnimation.stop()
            hideTimer.restart()
            bubble.opacity = 0
            bubble.y = 12
            showAnimation.restart()
        }

        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 44
        width: bubble.width
        height: bubble.height
        z: 90

        Rectangle {
            id: bubble

            width: toastLabel.implicitWidth + 2 * Theme.spacingL
            height: 36
            radius: height / 2
            color: Theme.surface
            border.width: 1
            border.color: Theme.stroke
            opacity: 0
            visible: opacity > 0 || showAnimation.running

            LText {
                id: toastLabel

                anchors.centerIn: parent
                text: toast.text
            }
        }

        ParallelAnimation {
            id: showAnimation

            OpacityAnimator { target: bubble; to: 1; duration: Theme.durationNormal; easing.type: Theme.easingEnter }
            YAnimator { target: bubble; to: 0; duration: Theme.durationNormal; easing.type: Theme.easingEnter }
        }

        ParallelAnimation {
            id: hideAnimation

            OpacityAnimator { target: bubble; to: 0; duration: Theme.durationFast; easing.type: Theme.easingExit }
            YAnimator { target: bubble; to: 6; duration: Theme.durationFast; easing.type: Theme.easingExit }
        }

        Timer {
            id: hideTimer

            interval: 2600
            onTriggered: hideAnimation.start()
        }
    }
}
