import QtQuick

// An icon of the user's icon theme (files, folders, places, drives), through the program's icon
// provider (src/IconProvider.h): Breeze's icons coloured for Lumen's light or dark theme.
Image {
    property string iconName
    property int size: 16

    width: size
    height: size
    sourceSize: Qt.size(size, size)
    source: iconName.length > 0 ? "image://icon/" + iconName + (Explorer.darkIcons ? "?dark" : "?light") : ""
    asynchronous: false
    smooth: true
}
