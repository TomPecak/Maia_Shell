#pragma once

// Explorer: what the File Explorer face says and shows about paths, on the data of Maia.Files
// (singleton of the program's own QML module, Maia.FilesApp). The names of places ("Home", "This
// PC", "Recycle Bin", a drive's label), the breadcrumb, the address bar's text, sizes and dates
// in words, the icons of the theme with their fallbacks, and the system clipboard of files (the
// same as Dolphin's and Nautilus's, so a copy here pastes there and back).
//
// Locations: an absolute path, "start" (the Home page), "computer" (This PC), "trash:" (the
// Recycle Bin, FolderModel's trash).

#include <QHash>
#include <QJSValue>
#include <QUrl>
#include <QObject>
#include <QStringList>
#include <QVariantList>
#include <QtQml/qqmlregistration.h>

#include "Files.h"

class QQmlEngine;
class QJSEngine;

class Explorer : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    // Grows when the names and icons of places change (home, places, drives): bindings use it as
    // their dependency ("Explorer.revision >= 0 ? Explorer.displayName(p) : ''")
    Q_PROPERTY(int revision READ revision NOTIFY revisionChanged)
    Q_PROPERTY(QString startPage READ startPage CONSTANT)
    Q_PROPERTY(QString computerPage READ computerPage CONSTANT)
    Q_PROPERTY(QString trashLocation READ trashLocation CONSTANT)
    // The standard places of the sidebars: the XDG folders the user did not hide (not the home folder)
    Q_PROPERTY(QStringList quickAccess READ quickAccess NOTIFY revisionChanged)
    // The paths on the clipboard (files copied or cut here or in another file manager)
    Q_PROPERTY(QStringList clipboardPaths READ clipboardPaths NOTIFY clipboardChanged)
    Q_PROPERTY(bool clipboardCut READ clipboardCut NOTIFY clipboardChanged)
    // The icons of the theme are coloured for a dark window (IconProvider: the application's palette)
    Q_PROPERTY(bool darkIcons READ darkIcons WRITE setDarkIcons NOTIFY darkIconsChanged)
    // The engine's Files (Maia.Files), set by Main.qml before the first window
    Q_PROPERTY(MaiaFiles::Files *files READ files WRITE setFiles NOTIFY revisionChanged)

public:
    explicit Explorer(QObject *parent = nullptr);
    static Explorer *create(QQmlEngine *engine, QJSEngine *);

    int revision() const { return m_revision; }
    static QString startPage() { return QStringLiteral("start"); }
    static QString computerPage() { return QStringLiteral("computer"); }
    static QString trashLocation() { return QStringLiteral("trash:"); }
    QStringList quickAccess() const;
    QStringList clipboardPaths() const { return m_clipboardPaths; }
    bool clipboardCut() const { return m_clipboardCut; }
    MaiaFiles::Files *files() const { return m_files; }
    bool darkIcons() const { return m_darkIcons; }
    void setDarkIcons(bool dark);
    void setFiles(MaiaFiles::Files *files);

    // --- Locations ---
    Q_INVOKABLE bool isFolderPath(const QString &location) const;
    Q_INVOKABLE bool isTrash(const QString &location) const;
    Q_INVOKABLE QString displayName(const QString &location) const;
    // "" at the top (Home, This PC); the file system's root is in This PC, the trash in Home
    Q_INVOKABLE QString parentLocation(const QString &location) const;
    // The breadcrumb: [{ name, path }], from the longest known root (the home folder, a drive)
    Q_INVOKABLE QVariantList segments(const QString &location) const;
    // The address bar's text, and back ("" when the text is not a place)
    Q_INVOKABLE QString toLocation(const QString &location) const;
    Q_INVOKABLE QString fromLocation(const QString &text) const;
    // The home folder as ~
    Q_INVOKABLE QString shortPath(const QString &path) const;

    // --- Words ---
    Q_INVOKABLE QString formatSize(double bytes) const;
    Q_INVOKABLE QString formatDate(double ms) const;
    Q_INVOKABLE QString formatRelative(double ms) const;

    // --- Icons ---
    // An icon of the theme: the entry's, else its generic one, else the media's, else "unknown"
    Q_INVOKABLE QString fileIcon(const QString &iconName, const QString &genericIconName, bool isDir) const;
    Q_INVOKABLE QString folderIcon(const QString &location) const;

    // --- Clipboard ---
    Q_INVOKABLE void copyToClipboard(const QStringList &paths, bool cut);
    Q_INVOKABLE void clearClipboard();

    // --- Dragging onto the Bookmarks (BookmarkDrop) ---
    // Folders dropped before the bookmark `before` ("" the end): added there, or moved there when
    // they are bookmarks already. callback(error) once per change ("" when done).
    Q_INVOKABLE void dropOnBookmarks(const QStringList &paths, const QString &before, const QJSValue &callback = {});
    // The paths a drop on the Bookmarks changes something for (not a standard place shown in Places)
    Q_INVOKABLE QStringList pinnable(const QStringList &paths) const;
    // The local paths of a drop's URLs; [] when one is not a local file
    Q_INVOKABLE QStringList localPaths(const QList<QUrl> &urls) const;
    // text/uri-list of paths (a drag's data)
    Q_INVOKABLE QString uriList(const QStringList &paths) const;

Q_SIGNALS:
    void revisionChanged();
    void clipboardChanged();
    void darkIconsChanged();

private:
    void bump();
    void readClipboard();

    MaiaFiles::Files *m_files = nullptr;
    QHash<QString, QString> m_placeIcons;
    int m_revision = 0;
    QStringList m_clipboardPaths;
    bool m_clipboardCut = false;
    bool m_darkIcons = false;
    mutable QHash<QString, QString> m_iconCache;
};
