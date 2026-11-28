import QtQuick
import org.kde.kirigami as Kirigami

// An icon of the user's icon theme (files, folders, places, applications). Drawn by Kirigami with
// the window's colours (Kirigami.Theme set from Lumen's theme in FileExplorerWindow): Breeze's
// icons paint parts in the colour scheme's text and accent colours, which a plain IconImage
// draws black, invisible on the dark theme.
Kirigami.Icon {
    property string iconName
    property int size: 16

    width: size
    height: size
    implicitWidth: size
    implicitHeight: size
    source: iconName
    fallback: "unknown"
}
