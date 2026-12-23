import QtQuick
import QtQuick.Templates as T
import org.kde.kirigami as Kirigami

import LumenFrontend

// Item of LMenu: icon, text and an arrow when the item opens a submenu.
// Disabled items are dimmed and do not react to the mouse.
//
// A choice (the frontends, a tray menu's toggles, a view's sort order): checkColumn, and `checked`
// draws the check mark in the icon's column, as Windows 11's menus. The item is not checkable: a
// click does not change `checked`, so a binding to the model's state stays.
//
//   LMenuItem { text: model.name; checkColumn: true; checked: model.active }
T.AbstractButton {
    id: item

    property string iconName
    // An application's icon instead (a theme name or an image URL: a tray menu's entries)
    property string iconSource
    // That icon is one grey on transparency: drawn in the text's colour
    property bool iconIsMask: false
    property color iconColor: Theme.textPrimary
    // The icon's column holds a check mark, shown while `checked`, instead of an icon
    property bool checkColumn: false
    property color checkColor: Theme.accent
    property bool hasSubmenu: false
    // Keyboard shortcut shown on the right, e.g. "Ctrl+C"
    property string shortcut
    // Keeps the hover fill while the submenu of the item is open
    property bool highlighted: false

    width: parent ? parent.width : implicitWidth
    implicitHeight: 32
    hoverEnabled: true
    focusPolicy: Qt.NoFocus
    leftInset: Theme.spacingXS
    rightInset: Theme.spacingXS
    leftPadding: Theme.spacingL
    rightPadding: Theme.spacingM

    Accessible.role: hasSubmenu ? Accessible.ButtonMenu : Accessible.MenuItem
    Accessible.name: text
    Accessible.checkable: checkColumn
    Accessible.checked: checkColumn && checked

    background: Rectangle {
        radius: Theme.radiusSmall
        color: !item.enabled ? "transparent"
             : item.pressed ? Theme.subtlePressed
             : (item.hovered || item.highlighted) ? Theme.subtleHover
             : "transparent"

        Behavior on color { ColorAnimation { duration: Theme.durationFast } }
    }

    contentItem: Item {
        LIcon {
            id: icon

            anchors.left: parent.left
            anchors.verticalCenter: parent.verticalCenter
            iconName: item.iconName
            size: 16
            tint: item.enabled ? item.iconColor : Theme.textTertiary
            visible: !item.checkColumn && item.iconSource === ""
        }

        LIcon {
            id: checkMark

            objectName: "checkMark"
            anchors.left: parent.left
            anchors.verticalCenter: parent.verticalCenter
            iconName: "checkmark-symbolic"
            size: 16
            tint: item.enabled ? item.checkColor : Theme.textTertiary
            visible: item.checkColumn && item.checked
        }

        Kirigami.Icon {
            anchors.left: parent.left
            anchors.verticalCenter: parent.verticalCenter
            width: 16
            height: 16
            visible: !item.checkColumn && item.iconSource !== ""
            source: item.iconSource
            isMask: item.iconIsMask
            color: item.enabled ? Theme.textPrimary : Theme.textTertiary
            opacity: item.enabled ? 1 : 0.4
        }

        LText {
            anchors.left: parent.left
            anchors.leftMargin: 16 + Theme.spacingM
            anchors.right: shortcutLabel.left
            anchors.rightMargin: Theme.spacingS
            anchors.verticalCenter: parent.verticalCenter
            text: item.text
            color: item.enabled ? Theme.textPrimary : Theme.textTertiary
        }

        LText {
            id: shortcutLabel

            anchors.right: arrow.visible ? arrow.left : parent.right
            anchors.rightMargin: arrow.visible ? Theme.spacingS : 0
            anchors.verticalCenter: parent.verticalCenter
            text: item.shortcut
            font.pixelSize: Theme.fontCaption
            color: Theme.textTertiary
        }

        LIcon {
            id: arrow

            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            visible: item.hasSubmenu
            iconName: "go-next-symbolic"
            size: 12
            tint: item.enabled ? Theme.textSecondary : Theme.textTertiary
        }
    }
}
