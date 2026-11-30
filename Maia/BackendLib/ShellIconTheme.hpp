#pragma once

// The icon theme of the shell's process: Oxygen, searched in ~/.local/share/icons (where Backend
// installs the icon themes it offers). Set before the frontend loads, in the server and in the
// client mode alike.
//
// It used to be set as a side effect of the old application icon provider (backend_app_icon); it is
// kept as it was, in the open. Choosing the icon theme belongs to the appearance service later
// (ROADMAP: the look per frontend).

#include <QDir>
#include <QIcon>
#include <QStringList>

inline void useShellIconTheme()
{
    QIcon::setThemeSearchPaths({QDir::homePath() + QStringLiteral("/.local/share/icons")});
    QIcon::setThemeName(QStringLiteral("oxygen"));
}
