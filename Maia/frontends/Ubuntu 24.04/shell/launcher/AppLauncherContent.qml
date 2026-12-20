import QtQuick
import QtQuick.Controls
import Maia.Apps
import GnomeFrontend

import "../dock"

Rectangle{
    id: root
    color: "#222222"
    width: 800
    height: 600
    //flags: /*Qt.BypassWindowManagerHint |*/ Qt.FramelessWindowHint

    signal appLaunched()

    FontLoader {
        id: notoSansRegular
        source: "../../assets/fonts/NotoSans-Regular.ttf"
    }

    // The dock's pinned applications: "Pin to Dash" adds one, "Unpin" takes it away
    DockPins {
        id: pins
    }

    // Every application, the matches of the search best first (the apps service)
    AppsModel {
        id: appsModel

        filter: searchField.text
    }

    GTextField {
        id: searchField
        placeholderText: "Search"

        height: 42
        width: 340

        anchors.top: parent.top
        anchors.topMargin: 20
        anchors.rightMargin: 1
        anchors.horizontalCenter: parent.horizontalCenter

    }


    GridView {
        id: appsGridView
        anchors.top: searchField.bottom
        anchors.topMargin: 20
        anchors.right: parent.right
        anchors.left: parent.left
        anchors.bottom: parent.bottom
        anchors.leftMargin: margins
        anchors.rightMargin: margins
        model: appsModel
        clip: true
        cellWidth: 181
        cellHeight: 181
        //cacheBuffer: 2147483647 - The cache with a high value has been disabled, performance issues arise with using the proxy model and application search, and there was an issue with displaying delegates in the grid view layout.

        property int margins: (root.width - 6*cellWidth)/2
        property int createdDelegates: 0

        delegate: Item {
            id: appDelegate
            width: appsGridView.cellWidth
            height: appsGridView.cellHeight

            Component.onCompleted: {
                appsGridView.createdDelegates++;
                //console.log("created delegates: " + appsGridView.createdDelegates)
            }


            // Roles through 'model' ('id' cannot be a property's name)
            required property var model
            readonly property string name: model.name
            readonly property string icon: model.icon
            readonly property string appId: model.id

            Rectangle {
                width: 145
                height: 145
                anchors.centerIn: parent
                color: appRectMouseArea.containsMouse ? ("#343434") : ("#222222")
                radius: 12

                Image{
                    id: appImage
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.top: parent.top
                    anchors.topMargin: 12
                    source: "image://icontheme/" + appDelegate.icon
                    width: 96
                    height: 96
                    sourceSize.height: 96
                    sourceSize.width: 96
                    cache: true
                    // Rendered in the GUI thread a few at a time between frames (IconThemeProvider)
                    asynchronous: true
                }

                Text{
                    anchors.top: appImage.bottom
                    anchors.topMargin: 11
                    anchors.right: parent.right
                    anchors.rightMargin: 12
                    anchors.left: parent.left
                    anchors.leftMargin:12

                    text: appDelegate.name
                    font.family: "Noto Sans"
                    font.pointSize: 11
                    color: "#FFFFFF"
                    horizontalAlignment: Text.AlignHCenter
                    elide: Text.ElideRight
                    renderType: Text.NativeRendering
                }

                MouseArea{
                    id: appRectMouseArea
                    anchors.fill: parent
                    hoverEnabled: true
                    acceptedButtons: Qt.LeftButton | Qt.RightButton

                    onClicked: (mouse)=> {
                                   if (mouse.button === Qt.LeftButton){
                                       root.appLaunched()
                                       // The session starts it, with the click's activation token
                                       Apps.launch(appDelegate.appId, [], root.Window.window)
                                   }
                               }
                    onPressed: (mouse)=> {
                                   if (mouse.button === Qt.RightButton){
                                       contextMenu.showMenu(appDelegate.appId)
                                   }
                               }
                }
            }
        }
    }

    GMenu{
        id: contextMenu

        width: 209

        property string app_id
        readonly property bool pinned: app_id.length > 0 && pins.ids.includes(app_id)

        GMenuItem{
            text: qsTr("New Window")
            onTriggered: {
                root.appLaunched()
                Apps.launch(contextMenu.app_id, [], root.Window.window)
            }
        }

        GMenuSeparator{
        }

        GMenuItem{
            text: contextMenu.pinned ? qsTr("Unpin") : qsTr("Pin to Dash")
            onTriggered: {
                const appId = contextMenu.app_id
                const report = error => {
                    if (error.length > 0)
                        console.warn("[Ubuntu] " + appId + ": " + error)
                }
                if (contextMenu.pinned)
                    pins.unpin(appId, report)
                else
                    pins.pin(appId, "", report)
            }
        }

        GMenuSeparator{
        }

        GMenuItem{
            active: false
            text: qsTr("App Details")
        }

        function showMenu(id){
            contextMenu.app_id = id
            popup()
        }
    }
}
