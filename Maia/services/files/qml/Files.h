#pragma once

// Files: the files service for QML (singleton). The connection, the user's places and drives,
// recent files, and the operations: new folder, rename, and the jobs (copy, move, the trash).
// A folder's content is a FolderModel.
//
// Data only: names of types and icons as the service gives them, sizes in bytes, times in ms;
// wording and looks are the program's. Paths are absolute; "trash:" is the trash (FolderModel).
//
//   Files.createFolder(folder, qsTr("New folder"), (name, error) => …)
//   const job = Files.copy(paths, folder)        // FileJob: progress, questions, end
//   job.finished.connect(() => view.select(job.created))

#include "FileData.h"
#include "FileJob.h"

#include <JsFunction.h>

#include <QJSValue>
#include <QList>
#include <QObject>
#include <QVariantList>
#include <QtQml/qqmlregistration.h>

class QQmlEngine;
class QJSEngine;

namespace MaiaFiles {

class Files : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    Q_PROPERTY(bool connected READ connected NOTIFY connectedChanged)
    Q_PROPERTY(QString homePath READ homePath NOTIFY homePathChanged)
    Q_PROPERTY(QString trashLocation READ trashLocation CONSTANT)
    // The standard places, followed live: [{ name, path, iconName, kind, hidden }], home first,
    // then the XDG folders that exist. The user can only hide one (setPlaceHidden).
    Q_PROPERTY(QVariantList places READ places NOTIFY placesChanged)
    // The user's bookmarks, in their order, followed live: [{ id, name, uri, path, iconName }]
    // (KDE's user-places.xbel: the same ones as Dolphin's)
    Q_PROPERTY(QVariantList bookmarks READ bookmarks NOTIFY bookmarksChanged)
    // [{ name, mountPoint, device, fsType, total, free, removable, isRoot }]
    Q_PROPERTY(QVariantList drives READ drives NOTIFY drivesChanged)
    // Recently used files, newest first (entries as maps); read by refreshRecent()
    Q_PROPERTY(QVariantList recent READ recent NOTIFY recentChanged)
    // The jobs that run (FileJob), oldest first
    Q_PROPERTY(QList<QObject *> jobs READ jobs NOTIFY jobsChanged)

public:
    explicit Files(QObject *parent = nullptr);
    ~Files() override;

    static Files *create(QQmlEngine *, QJSEngine *);

    bool connected() const;
    QString homePath() const { return m_homePath; }
    static QString trashLocation() { return QStringLiteral("trash:"); }
    QVariantList places() const { return m_places; }
    QVariantList bookmarks() const { return m_bookmarks; }
    QVariantList drives() const { return m_drives; }
    QVariantList recent() const { return m_recent; }
    QList<QObject *> jobs() const;

    Q_INVOKABLE void refreshPlaces();
    Q_INVOKABLE void refreshDrives();
    Q_INVOKABLE void refreshRecent(int limit = 50);

    // callback(entry | null, error)
    Q_INVOKABLE void stat(const QString &path, const QJSValue &callback);
    // A free name from baseName ("New folder (2)"); callback(name, error)
    Q_INVOKABLE void createFolder(const QString &parent, const QString &baseName, const QJSValue &callback = {});
    // callback(error): "" when done
    Q_INVOKABLE void rename(const QString &parent, const QString &oldName, const QString &newName, const QJSValue &callback = {});

    // Bookmarks; callback(error): "" when done. before: the id of a bookmark, "" the end.
    // Adding a standard place shows it again when it was hidden.
    Q_INVOKABLE void addBookmark(const QString &path, const QString &name = {}, const QString &before = {}, const QJSValue &callback = {});
    Q_INVOKABLE void removeBookmark(const QString &id, const QJSValue &callback = {});
    Q_INVOKABLE void renameBookmark(const QString &id, const QString &name, const QJSValue &callback = {});
    Q_INVOKABLE void moveBookmark(const QString &id, const QString &before, const QJSValue &callback = {});
    Q_INVOKABLE void setPlaceHidden(const QString &path, bool hidden, const QJSValue &callback = {});
    // The bookmark of a path ({} none)
    Q_INVOKABLE QVariantMap bookmarkOf(const QString &path) const;

    // Jobs. conflicts: "ask" (the job's questions), "replace", "skip", "keepBoth"
    Q_INVOKABLE MaiaFiles::FileJob *copy(const QStringList &sources, const QString &destination, const QString &conflicts = QStringLiteral("ask"));
    Q_INVOKABLE MaiaFiles::FileJob *move(const QStringList &sources, const QString &destination, const QString &conflicts = QStringLiteral("ask"));
    Q_INVOKABLE MaiaFiles::FileJob *trash(const QStringList &paths);
    // ids: the trashId of FolderModel's entries in "trash:"
    Q_INVOKABLE MaiaFiles::FileJob *restore(const QStringList &ids);
    Q_INVOKABLE MaiaFiles::FileJob *purge(const QStringList &ids);
    Q_INVOKABLE MaiaFiles::FileJob *emptyTrash();

    // Paths, without the disk
    Q_INVOKABLE QString parentPath(const QString &path) const;
    Q_INVOKABLE QString joinPath(const QString &folder, const QString &name) const;
    Q_INVOKABLE QString fileName(const QString &path) const;
    // `path` is `folder` or lies below it
    Q_INVOKABLE bool isWithin(const QString &path, const QString &folder) const;

Q_SIGNALS:
    void connectedChanged();
    void homePathChanged();
    void placesChanged();
    void bookmarksChanged();
    void drivesChanged();
    void recentChanged();
    void jobsChanged();
    // Any job ended (for messages of the program: "3 items moved to the trash", failures)
    void jobFinished(MaiaFiles::FileJob *job);

private:
    FileJob *startJob(FileJob::Kind kind, const QStringList &items, const QString &destination, const QString &conflicts);
    // A JS callback through the connection's thread is a JsFunction (JsFunction.h)
    void call(const JsFunction &callback, const QJSValueList &arguments);
    void loadAll();

    QString m_homePath;
    QVariantList m_places;
    QVariantList m_bookmarks;
    quint64 m_placesWatch = 0;
    QVariantList m_drives;
    QVariantList m_recent;
    int m_recentLimit = 0;
    QList<FileJob *> m_jobs;
};

} // namespace MaiaFiles
