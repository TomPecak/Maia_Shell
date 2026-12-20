import QtQuick
import QtQuick.Templates as T

import LumenFrontend

// Fluent combo box. model: [{ text, value }], or a list model with textRole and valueRole;
// currentValue / indexOfValue() as in Qt Quick Controls.
//
// textOf: an item's words made of several roles (function (item) → text, item: the row's roles);
// the box's own text is then displayText, set by the user of the box.
//
// value: the item of this value is the current one. Set it instead of binding currentIndex to
// indexOfValue(): that binding does not follow the model (indexOfValue reads the model the box has
// at that moment), so when a service gives the list and the value in one change and the value is
// read first, it finds nothing in the old list and the first item is shown (the first terminal
// instead of the user's one). A value the model does not have shows none.
T.ComboBox {
    id: control

    // undefined: currentIndex is left as it is set
    property var value
    property var textOf: null

    // The row of `value` in the model, read from the model itself: it follows the model and the
    // value both, in whatever order they change
    readonly property int valueIndex: {
        void d.again
        if (value === undefined)
            return -1
        // A JS array comes as a sequence, not an Array (Array.isArray is false)
        const items = model
        if (items && typeof items === "object" && typeof items.length === "number") {
            for (let i = 0; i < items.length; ++i) {
                if (items[i] && items[i][valueRole] === value)
                    return i
            }
            return -1
        }
        return indexOfValue(value)
    }

    // The item of `value` again (after a choice that was not saved: the value stayed)
    function showValue() {
        if (value === undefined)
            return
        ++d.again
        currentIndex = Qt.binding(() => control.valueIndex)
    }

    onValueChanged: showValue()
    // A new model: the box puts its first item in place itself, after its signals; the value's one
    // again once it is done (still before the frame is drawn)
    onModelChanged: Qt.callLater(showValue)
    onCountChanged: Qt.callLater(showValue)
    Component.onCompleted: showValue()

    QtObject {
        id: d

        property int again: 0
    }

    textRole: "text"
    valueRole: "value"
    hoverEnabled: true
    leftPadding: Theme.spacingM
    rightPadding: 32

    implicitWidth: 240
    implicitHeight: 32
    opacity: enabled ? 1 : 0.45

    contentItem: LText {
        text: control.displayText
        elide: Text.ElideRight
        verticalAlignment: Text.AlignVCenter
    }

    indicator: LIcon {
        x: control.width - width - Theme.spacingM
        anchors.verticalCenter: parent.verticalCenter
        iconName: "go-down-symbolic"
        size: 12
        tint: Theme.textSecondary
    }

    background: Rectangle {
        radius: Theme.radiusSmall
        color: control.pressed ? Theme.subtlePressed : control.hovered ? Qt.tint(Theme.control, Theme.subtleHover) : Theme.control
        border.width: 1
        border.color: control.visualFocus ? Theme.accent : Theme.stroke
    }

    delegate: T.ItemDelegate {
        id: item

        required property var modelData
        required property int index

        width: ListView.view.width
        implicitHeight: 36
        hoverEnabled: true
        highlighted: control.highlightedIndex === index

        contentItem: LText {
            leftPadding: Theme.spacingM
            text: control.textOf ? control.textOf(item.modelData) : item.modelData[control.textRole]
            verticalAlignment: Text.AlignVCenter
        }

        background: Rectangle {
            radius: Theme.radiusSmall
            color: item.highlighted || item.hovered ? Theme.subtleHover : "transparent"

            Rectangle {
                visible: control.currentIndex === item.index
                anchors.verticalCenter: parent.verticalCenter
                width: 3
                height: 16
                radius: 1.5
                color: Theme.accent
            }
        }
    }

    popup: T.Popup {
        y: control.height + 2
        width: control.width
        implicitHeight: Math.min(contentItem.implicitHeight + 2 * padding, 320)
        padding: 4

        enter: Transition { NumberAnimation { property: "opacity"; from: 0; to: 1; duration: Theme.durationFast } }
        exit: Transition { NumberAnimation { property: "opacity"; from: 1; to: 0; duration: Theme.durationFast } }

        contentItem: ListView {
            clip: true
            implicitHeight: contentHeight
            model: control.delegateModel
            currentIndex: control.highlightedIndex
        }

        background: Rectangle {
            radius: Theme.radiusMedium
            color: Theme.surface
            border.width: 1
            border.color: Theme.stroke
        }
    }
}
