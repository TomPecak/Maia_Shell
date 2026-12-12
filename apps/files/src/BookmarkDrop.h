#pragma once

// What a drop on the Bookmarks of the navigation pane does, without the disk or the service:
// Explorer::dropOnBookmarks carries it out through Maia.Files.
//
// Folders dropped before a bookmark (or at the end) land there in the order they were dragged: a
// folder that is a bookmark already moves there (no second bookmark of it; this is also how the
// bookmarks are reordered by dragging), any other one is added there. The service checks that
// each one is a folder.
//
// The paths come from this window (the entries of a folder, a bookmark) or, later, from another
// program (text/uri-list: only local files are places).

#include <QByteArray>
#include <QList>
#include <QString>
#include <QStringList>
#include <QUrl>
#include <QVariantList>

namespace BookmarkDrop
{
struct Step {
    enum Kind { Add, Move };
    Kind kind;
    // Add: the folder; Move: the bookmark's id
    QString path;
    QString id;

    bool operator==(const Step &other) const = default;
};

// The steps for `paths` dropped before the bookmark `before` ("" the end), given the bookmarks
// now ([{ id, path, … }] as Files.bookmarks). Each path once; one dropped where it already is is
// left as it is.
QList<Step> plan(const QStringList &paths, const QVariantList &bookmarks, const QString &before);

// The paths a drop on the Bookmarks changes something for: not the standard places shown in
// Places already ([{ path, hidden }] as Files.places; a hidden one is shown again by a drop)
QStringList pinnable(const QStringList &paths, const QVariantList &places);

// The local paths of dropped URLs ("file:///home/a%20b" -> "/home/a b"); none when any of them is
// not a local file (a web address, a remote place: not a folder of the bookmarks)
QStringList localPaths(const QList<QUrl> &urls);

// text/uri-list of paths, for a drag that leaves the window
QByteArray uriList(const QStringList &paths);
} // namespace BookmarkDrop
