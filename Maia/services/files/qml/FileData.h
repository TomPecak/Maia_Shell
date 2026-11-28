#pragma once

// The values of the files service as Qt has them: copies of the Cap'n Proto messages, made in the
// connection's thread and handed to the GUI thread (contract ../contract/files.capnp).

#include <QList>
#include <QMetaType>
#include <QString>
#include <QStringList>
#include <QVariantMap>

namespace MaiaFiles {

struct FileEntry {
    QString name;
    bool isDir = false;
    bool isSymlink = false;
    bool isHidden = false;
    quint64 size = 0;
    qint64 modified = 0; // ms since 1970
    QString mimeType;
    QString typeName;
    QString iconName;
    QString genericIconName;
    QString location; // the folder it lies in (in the trash: where it came from)
    bool canWrite = false;
    bool isExecutable = false;
    QString symlinkTarget;

    // Only in the trash
    QString trashId;
    QString originalPath;
    qint64 deleted = 0;
    QString trashFile; // the file itself, inside the trash

    // Where the file is now
    QString path() const;
    QVariantMap toMap() const;
};

// "/home/a" + "b" → "/home/a/b", "/" + "b" → "/b"
QString joinPath(const QString &folder, const QString &name);

// A standard place (the home folder, an XDG folder): the user can only hide it
struct PlaceData {
    QString name;
    QString path;
    QString iconName;
    QString kind; // "home", "desktop", "documents", "downloads", "music", "pictures", "videos", "templates", "publicShare"
    bool hidden = false;
    QVariantMap toMap() const;
};

// One of the user's bookmarks (in KDE's user-places.xbel, shared with Dolphin)
struct BookmarkData {
    QString id;
    QString name;
    QString uri;
    QString path; // "" for other schemes than file://
    QString iconName;
    QVariantMap toMap() const;
};

struct DriveData {
    QString name;
    QString mountPoint;
    QString device;
    QString fsType;
    quint64 total = 0;
    quint64 free = 0;
    bool removable = false;
    bool isRoot = false;
    QVariantMap toMap() const;
};

// What a folder's (or a search's, or the trash's) listener heard
struct DirectoryEvent {
    enum Type { Batch, Done, Added, Removed, Changed, Failed };
    DirectoryEvent() = default;
    explicit DirectoryEvent(Type t, QList<FileEntry> e = {})
        : type(t)
        , entries(std::move(e))
    {
    }
    Type type = Batch;
    QList<FileEntry> entries;
    QStringList names; // Removed: names in the folder; in the trash: ids
    quint32 count = 0;
    QString message;
};

// What a job's listener heard
struct JobEvent {
    enum Type { Progress, Conflict, Finished };
    explicit JobEvent(Type t = Progress)
        : type(t)
    {
    }
    Type type = Progress;
    quint64 doneBytes = 0;
    quint64 totalBytes = 0;
    quint32 doneItems = 0;
    quint32 totalItems = 0;
    QString current;
    // Conflict: the item that goes, and the one that is there
    FileEntry source;
    FileEntry existing;
    quint64 question = 0;
    // Finished
    bool ok = false;
    QString message;
    QStringList created;
};

} // namespace MaiaFiles

Q_DECLARE_METATYPE(MaiaFiles::FileEntry)
