#pragma once

// The connection of a program to the FileService of the files service. One per process
// (instance()), shared by Files, FolderModel and FileJob.
//
// Every request is answered in the GUI thread, by a callback; a `context` object that is gone by
// then drops the answer. Subscriptions (a folder, a search, the trash) and jobs have numbers: their
// events come to their callback until unsubscribe() / the job's end. The connection's end tells
// every job it failed and ends every subscription (connectedChanged: subscribe again).
//
// Socket: $MAIA_FILES_SOCKET, or $XDG_RUNTIME_DIR/maia/files-$WAYLAND_DISPLAY.sock

#include "FileData.h"
#include "ServiceLink.h"

#include "files.capnp.h"

#include <QHash>
#include <QPointer>

#include <functional>
#include <map>
#include <optional>

namespace MaiaFiles {

class FilesConnection final : public ServiceLink
{
    Q_OBJECT

public:
    explicit FilesConnection(const QString &socketPath, QObject *parent = nullptr);
    ~FilesConnection() override;

    static FilesConnection *instance();
    static QString defaultSocketPath();

    // --- Requests (answers in the GUI thread; none without a connection) ---
    void info(QObject *context, std::function<void(const QString &homePath)> done);
    void places(QObject *context, std::function<void(const QList<PlaceData> &)> done);
    void drives(QObject *context, std::function<void(const QList<DriveData> &)> done);
    void recent(int limit, QObject *context, std::function<void(const QList<FileEntry> &)> done);
    // error "" when found
    void stat(const QString &path, QObject *context, std::function<void(const FileEntry &, const QString &error)> done);
    void createFolder(const QString &parent, const QString &baseName, QObject *context,
                      std::function<void(const QString &name, const QString &error)> done);
    void rename(const QString &parent, const QString &oldName, const QString &newName, QObject *context,
                std::function<void(const QString &error)> done);

    // --- Subscriptions ---
    using DirectoryCallback = std::function<void(const DirectoryEvent &)>;
    quint64 watchDirectory(const QString &path, QObject *context, DirectoryCallback callback);
    quint64 search(const QString &path, const QString &query, QObject *context, DirectoryCallback callback);
    // The trash as a folder: entries with trashId; Removed names are ids
    quint64 watchTrash(QObject *context, DirectoryCallback callback);
    // The standard places and the bookmarks, whole, at once and after every change
    using PlacesCallback = std::function<void(const QList<PlaceData> &, const QList<BookmarkData> &)>;
    quint64 watchPlaces(QObject *context, PlacesCallback callback);
    void unsubscribe(quint64 id);

    // --- Bookmarks (the answer's error "" when done) ---
    using Done = std::function<void(const QString &error)>;
    void addBookmark(const QString &path, const QString &name, const QString &before, QObject *context, Done done);
    void removeBookmark(const QString &id, QObject *context, Done done);
    void renameBookmark(const QString &id, const QString &name, QObject *context, Done done);
    void moveBookmark(const QString &id, const QString &before, QObject *context, Done done);
    void setPlaceHidden(const QString &path, bool hidden, QObject *context, Done done);

    // --- Jobs ---
    enum class JobKind { Copy, Move, Trash, Restore, Purge, EmptyTrash };
    // policy: Contract::ConflictPolicy (ask, replace, skip, keepBoth)
    using JobCallback = std::function<void(const JobEvent &)>;
    quint64 startJob(JobKind kind, const QStringList &items, const QString &destination, int policy, QObject *context,
                     JobCallback callback);
    // choice: Contract::ConflictChoice (replace, skip, keepBoth, cancel)
    void answerConflict(quint64 job, quint64 question, int choice, bool forAll);
    void cancelJob(quint64 job);

protected:
    void connected(capnp::Capability::Client bootstrap, kj::TaskSet &tasks) override;
    void disconnected() override;

private:
    friend class DirectoryListenerImpl;
    friend class TrashListenerImpl;
    friend class JobListenerImpl;
    friend class PlacesListenerImpl;

    struct Subscriber {
        QPointer<QObject> context;
        DirectoryCallback callback;
    };
    struct PlacesWatcher {
        QPointer<QObject> context;
        PlacesCallback callback;
    };
    struct Job {
        QPointer<QObject> context;
        JobCallback callback;
    };

    // GUI thread
    void deliverDirectory(quint64 id, const DirectoryEvent &event);
    void deliverJob(quint64 id, const JobEvent &event);
    void deliverPlaces(quint64 id, const QList<PlaceData> &places, const QList<BookmarkData> &bookmarks);
    void resultRequest(QObject *context, Done done, std::function<kj::Promise<QString>()> send);
    quint64 subscribe(QObject *context, DirectoryCallback callback);
    void failAll(const QString &message);

    QHash<quint64, Subscriber> m_subscribers;
    QHash<quint64, PlacesWatcher> m_placesWatchers;
    QHash<quint64, Job> m_jobs;
    quint64 m_nextId = 1; // GUI thread only

    // KJ thread
    std::optional<Contract::FileService::Client> m_service;
    std::map<quint64, capnp::Capability::Client> m_handles; // subscriptions and jobs: dropping one ends it
    std::map<std::pair<quint64, quint64>, kj::Own<kj::PromiseFulfiller<std::pair<int, bool>>>> m_questions;
    quint64 m_nextQuestion = 1;
};

} // namespace MaiaFiles
