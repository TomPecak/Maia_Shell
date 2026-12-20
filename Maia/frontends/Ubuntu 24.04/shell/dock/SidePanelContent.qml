import QtQuick
import QtQuick.Controls
import org.kde.kirigami as Kirigami
import Maia.Apps
import Maia.Windows as Windows

import GnomeFrontend

// Ubuntu's dock: the pinned applications and the running ones in one column, one button per
// application (all its windows together), as GNOME's dash. The pinned ones come first, in the
// user's order, whether they run or not; the running ones not pinned follow. A running
// application has a dot for each of its windows (up to four) on the screen's side, the focused one
// a lighter background. The windows come from the Maia window service (Maia.Windows: TasksModel),
// the pinned applications from the apps service (DockPins: Ubuntu's own list "dock").
//
// A click starts a pinned application that does not run, or brings the application forward (its
// window, or the next of its windows; the focused one alone is minimized); a middle click opens a
// new window of it; a right click its menu (New Window, Pin to Dash or Unpin, Quit). The last
// button opens the app launcher.
Rectangle {
    id: root
    implicitHeight: 600
    implicitWidth: 66
    color: "#C0131313"

    signal launcherButtonClicked()

    DockPins {
        id: pins
    }

    // The pinned applications first, then the running ones; one row per application, an
    // application with several windows is a group, its windows are the children of the row
    Windows.TasksModel {
        id: tasksModel

        groupMode: Windows.TasksModel.GroupApplications
        groupInline: false
        sortMode: Windows.TasksModel.SortManual
        launchers: pins
    }

    // Through the apps service: the session starts it, with the activation token of the dock's window
    function launch(appId) {
        if (!appId)
            return
        Apps.launch(appId, [], root.Window.window, error => {
            if (error.length > 0)
                console.warn("[Ubuntu] " + appId + ": " + error)
        })
    }

    // A click on a running application:
    // - one window: brings it to the front, or minimizes it when it is already focused
    // - several windows: the first click brings the last used one to the front, the next clicks
    //   (while the application is focused) go to its next window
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

    // "Quit": every window of the application that has the first of these (rows may have moved
    // since the menu opened)
    function quit(windowIds) {
        if (!windowIds || windowIds.length === 0)
            return
        for (let row = 0; row < tasksModel.count; ++row) {
            const ids = tasksModel.data(tasksModel.makeModelIndex(row), Windows.AbstractTasksModel.WinIdList) || []
            if (ids.indexOf(windowIds[0]) >= 0) {
                tasksModel.requestClose(tasksModel.makeModelIndex(row))
                return
            }
        }
    }

    GMenu {
        id: appMenu

        width: 194
        popupType: Popup.Native

        property string appId
        property var windowIds: []
        readonly property bool pinned: appId.length > 0 && pins.ids.includes(appId)

        GMenuItem {
            objectName: "newWindowItem"
            text: qsTr("New Window")
            onTriggered: root.launch(appMenu.appId)
        }

        GMenuSeparator {
        }

        GMenuItem {
            objectName: "pinItem"
            text: appMenu.pinned ? qsTr("Unpin") : qsTr("Pin to Dash")
            onTriggered: {
                const appId = appMenu.appId
                const report = error => {
                    if (error.length > 0)
                        console.warn("[Ubuntu] " + appId + ": " + error)
                }
                if (appMenu.pinned)
                    pins.unpin(appId, report)
                else
                    pins.pin(appId, "", report)
            }
        }

        GMenuSeparator {
        }

        GMenuItem {
            active: false
            text: qsTr("App Details")
        }

        GMenuSeparator {
        }

        GMenuItem {
            objectName: "quitItem"
            active: appMenu.windowIds.length > 0
            text: appMenu.windowIds.length > 1 ? qsTr("Quit %1 Windows").arg(appMenu.windowIds.length) : qsTr("Quit")
            onTriggered: root.quit(appMenu.windowIds)
        }

        function showMenu(appId, windowIds) {
            appMenu.appId = appId
            appMenu.windowIds = windowIds
            popup()
        }
    }

    Column {
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.leftMargin: 3
        anchors.right: parent.right
        anchors.rightMargin: 3
        anchors.topMargin: 6
        anchors.bottom: allProgramsButton.top
        spacing: 3

        Repeater {
            model: tasksModel

            delegate: Control {
                id: button

                required property var model
                required property int index
                // "firefox.desktop"; "" for an application not known
                readonly property string appId: {
                    const url = String(model.LauncherUrlWithoutIcon || "")
                    return url.startsWith("applications:") ? url.substring(13) : ""
                }
                // A pinned application that does not run
                readonly property bool launcher: model.IsLauncher === true
                readonly property bool focused: model.IsActive === true
                readonly property var windowIds: launcher ? [] : (model.WinIdList || [])
                // A dot for each window, up to four (a running application has at least one)
                readonly property int dots: launcher ? 0 : Math.min(4, Math.max(1, windowIds.length))

                objectName: "dock:" + (appId.length > 0 ? appId : model.display)
                width: parent.width
                height: width
                hoverEnabled: true
                Accessible.name: model.AppName || model.display
                Accessible.role: Accessible.Button

                contentItem: Item {
                    Kirigami.Icon {
                        anchors.centerIn: parent
                        width: 48
                        height: 48
                        source: button.model.decoration
                    }
                }

                background: Rectangle {
                    anchors.fill: parent
                    color: button.focused ? "#2cffffff"
                         : button.hovered ? (buttonArea.pressed ? "#3cffffff" : "#1cffffff") : "#00000000"
                    radius: 12

                    Behavior on color {
                        ColorAnimation {
                            duration: 150
                        }
                    }
                }

                // The running dots, on the screen's side, as Ubuntu's dock
                Column {
                    objectName: "runningDots"
                    x: -1
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 3

                    Repeater {
                        model: button.dots

                        delegate: Rectangle {
                            width: 4
                            height: 4
                            radius: 2
                            color: UIStyle.accentColor
                        }
                    }
                }

                MouseArea {
                    id: buttonArea

                    anchors.fill: parent
                    acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton

                    onClicked: mouse => {
                        if (mouse.button === Qt.LeftButton) {
                            if (button.launcher)
                                root.launch(button.appId)
                            else
                                root.activateApplication(button.index)
                        } else if (mouse.button === Qt.MiddleButton) {
                            root.launch(button.appId)
                        }
                    }
                    onPressed: mouse => {
                        if (mouse.button === Qt.RightButton && button.appId.length > 0)
                            appMenu.showMenu(button.appId, button.windowIds)
                    }
                }
            }
        }
    }

    Button {
        id: allProgramsButton
        objectName: "showAppsButton"
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 6
        anchors.right: parent.right
        anchors.rightMargin: 3
        anchors.left: parent.left
        anchors.leftMargin: 3
        height: allProgramsButton.width

        icon.source: "../../assets/images/launcher.svg"
        icon.height: allProgramsButton.height - 30
        icon.width: allProgramsButton.height - 30

        background: Rectangle {
            color: allProgramsButton.hovered ? (allProgramsButton.down ? "#3cffffff" : "#1cffffff") : ("#00000000")
            border.width: 0
            radius: 12

            Behavior on color {
                ColorAnimation {
                    duration: 150
                }
            }
        }
        onClicked: {
            root.launcherButtonClicked();
        }
    }
}
