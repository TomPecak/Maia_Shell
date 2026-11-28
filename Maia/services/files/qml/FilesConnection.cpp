#include "FilesConnection.h"

#include <QCoreApplication>
#include <QDebug>
#include <QTimer>

namespace MaiaFiles {

namespace C = Contract;

namespace {

FilesConnection *s_instance = nullptr;

QString toQString(capnp::Text::Reader text)
{
    return QString::fromUtf8(text.cStr(), int(text.size()));
}

FileEntry readEntry(C::Entry::Reader e)
{
    FileEntry entry;
    entry.name = toQString(e.getName());
    entry.isDir = e.getIsDir();
    entry.isSymlink = e.getIsSymlink();
    entry.isHidden = e.getIsHidden();
    entry.size = e.getSize();
    entry.modified = e.getModified();
    entry.mimeType = toQString(e.getMimeType());
    entry.typeName = toQString(e.getTypeName());
    entry.iconName = toQString(e.getIconName());
    entry.genericIconName = toQString(e.getGenericIconName());
    entry.location = toQString(e.getLocation());
    entry.canWrite = e.getCanWrite();
    entry.isExecutable = e.getIsExecutable();
    entry.symlinkTarget = toQString(e.getSymlinkTarget());
    return entry;
}

QList<FileEntry> readEntries(capnp::List<C::Entry>::Reader list)
{
    QList<FileEntry> entries;
    entries.reserve(list.size());
    for (auto e : list)
        entries.append(readEntry(e));
    return entries;
}

// The trash's file of an item: <trash>/info/x.trashinfo → <trash>/files/x
QString trashFileOf(const QString &id)
{
    const int info = id.lastIndexOf(QStringLiteral("/info/"));
    if (info < 0 || !id.endsWith(QStringLiteral(".trashinfo")))
        return {};
    const QString stem = id.mid(info + 6, id.size() - info - 6 - 10);
    return id.left(info) + QStringLiteral("/files/") + stem;
}

QList<PlaceData> readPlaces(capnp::List<C::Place>::Reader list)
{
    static const char *const kinds[] = {"home", "desktop", "documents", "downloads", "music",
                                        "pictures", "videos", "templates", "publicShare"};
    QList<PlaceData> places;
    for (auto p : list) {
        const int kind = int(p.getKind());
        places.append({toQString(p.getName()), toQString(p.getPath()), toQString(p.getIconName()),
                       kind >= 0 && kind < 9 ? QString::fromLatin1(kinds[kind]) : QString(), p.getHidden()});
    }
    return places;
}

QList<BookmarkData> readBookmarks(capnp::List<C::Bookmark>::Reader list)
{
    QList<BookmarkData> bookmarks;
    for (auto b : list)
        bookmarks.append({toQString(b.getId()), toQString(b.getName()), toQString(b.getUri()), toQString(b.getPath()), toQString(b.getIconName())});
    return bookmarks;
}

QList<FileEntry> readTrashed(capnp::List<C::TrashedEntry>::Reader list)
{
    QList<FileEntry> entries;
    entries.reserve(list.size());
    for (auto t : list) {
        FileEntry entry = readEntry(t.getEntry());
        entry.trashId = toQString(t.getId());
        entry.originalPath = toQString(t.getOriginalPath());
        entry.deleted = t.getDeleted();
        entry.trashFile = trashFileOf(entry.trashId);
        entries.append(std::move(entry));
    }
    return entries;
}

QString resultError(C::Result::Reader result)
{
    if (result.getOk())
        return {};
    const QString message = toQString(result.getMessage());
    return message.isEmpty() ? QStringLiteral("It did not work") : message;
}

void setTexts(capnp::List<capnp::Text>::Builder list, const QStringList &texts)
{
    for (int i = 0; i < texts.size(); ++i)
        list.set(i, texts.at(i).toUtf8().constData());
}

QString notRunning()
{
    return QStringLiteral("The files service is not running");
}

} // namespace

// --- The service's calls (KJ thread): read into Qt values here, delivered in the GUI thread ---

class DirectoryListenerImpl final : public C::DirectoryListener::Server
{
public:
    DirectoryListenerImpl(FilesConnection *connection, quint64 id)
        : m_connection(connection)
        , m_id(id)
    {
    }

protected:
    kj::Promise<void> batch(BatchContext context) override
    {
        return send(DirectoryEvent(DirectoryEvent::Batch, readEntries(context.getParams().getEntries())));
    }

    kj::Promise<void> snapshotDone(SnapshotDoneContext context) override
    {
        DirectoryEvent event{DirectoryEvent::Done};
        event.count = context.getParams().getCount();
        return send(std::move(event));
    }

    kj::Promise<void> added(AddedContext context) override
    {
        return send(DirectoryEvent(DirectoryEvent::Added, readEntries(context.getParams().getEntries())));
    }

    kj::Promise<void> removed(RemovedContext context) override
    {
        DirectoryEvent event{DirectoryEvent::Removed};
        for (auto name : context.getParams().getNames())
            event.names.append(toQString(name));
        return send(std::move(event));
    }

    kj::Promise<void> changed(ChangedContext context) override
    {
        return send(DirectoryEvent(DirectoryEvent::Changed, readEntries(context.getParams().getEntries())));
    }

    kj::Promise<void> failed(FailedContext context) override
    {
        DirectoryEvent event{DirectoryEvent::Failed};
        event.message = toQString(context.getParams().getMessage());
        return send(std::move(event));
    }

private:
    kj::Promise<void> send(DirectoryEvent event)
    {
        m_connection->toGui([c = m_connection, id = m_id, event = std::move(event)] { c->deliverDirectory(id, event); });
        return kj::READY_NOW;
    }

    FilesConnection *m_connection;
    quint64 m_id;
};

class TrashListenerImpl final : public C::TrashListener::Server
{
public:
    TrashListenerImpl(FilesConnection *connection, quint64 id)
        : m_connection(connection)
        , m_id(id)
    {
    }

protected:
    kj::Promise<void> snapshot(SnapshotContext context) override
    {
        DirectoryEvent batch{DirectoryEvent::Batch, readTrashed(context.getParams().getEntries())};
        DirectoryEvent done{DirectoryEvent::Done};
        done.count = quint32(batch.entries.size());
        m_connection->toGui([c = m_connection, id = m_id, batch = std::move(batch), done = std::move(done)] {
            c->deliverDirectory(id, batch);
            c->deliverDirectory(id, done);
        });
        return kj::READY_NOW;
    }

    kj::Promise<void> changes(ChangesContext context) override
    {
        auto p = context.getParams();
        DirectoryEvent added{DirectoryEvent::Added, readTrashed(p.getAdded())};
        DirectoryEvent removed{DirectoryEvent::Removed};
        for (auto id : p.getRemoved())
            removed.names.append(toQString(id));
        m_connection->toGui([c = m_connection, id = m_id, added = std::move(added), removed = std::move(removed)] {
            if (!removed.names.isEmpty())
                c->deliverDirectory(id, removed);
            if (!added.entries.isEmpty())
                c->deliverDirectory(id, added);
        });
        return kj::READY_NOW;
    }

private:
    FilesConnection *m_connection;
    quint64 m_id;
};

class PlacesListenerImpl final : public C::PlacesListener::Server
{
public:
    PlacesListenerImpl(FilesConnection *connection, quint64 id)
        : m_connection(connection)
        , m_id(id)
    {
    }

protected:
    kj::Promise<void> changed(ChangedContext context) override
    {
        auto p = context.getParams();
        QList<PlaceData> places = readPlaces(p.getPlaces());
        QList<BookmarkData> bookmarks = readBookmarks(p.getBookmarks());
        m_connection->toGui([c = m_connection, id = m_id, places = std::move(places), bookmarks = std::move(bookmarks)] {
            c->deliverPlaces(id, places, bookmarks);
        });
        return kj::READY_NOW;
    }

private:
    FilesConnection *m_connection;
    quint64 m_id;
};

class JobListenerImpl final : public C::JobListener::Server
{
public:
    JobListenerImpl(FilesConnection *connection, quint64 job)
        : m_connection(connection)
        , m_job(job)
    {
    }

protected:
    kj::Promise<void> progress(ProgressContext context) override
    {
        auto p = context.getParams();
        JobEvent event{JobEvent::Progress};
        event.doneBytes = p.getDoneBytes();
        event.totalBytes = p.getTotalBytes();
        event.doneItems = p.getDoneItems();
        event.totalItems = p.getTotalItems();
        event.current = toQString(p.getCurrent());
        send(std::move(event));
        return kj::READY_NOW;
    }

    // Waits for the user's answer (answerConflict); the job waits with it
    kj::Promise<void> conflict(ConflictContext context) override
    {
        auto p = context.getParams();
        JobEvent event{JobEvent::Conflict};
        event.source = readEntry(p.getSource());
        event.existing = readEntry(p.getExisting());
        event.question = m_connection->m_nextQuestion++;
        auto answer = kj::newPromiseAndFulfiller<std::pair<int, bool>>();
        m_connection->m_questions[{m_job, event.question}] = kj::mv(answer.fulfiller);
        send(std::move(event));
        return answer.promise.then([context](std::pair<int, bool> choice) mutable {
            auto results = context.getResults();
            results.setChoice(C::ConflictChoice(choice.first));
            results.setForAll(choice.second);
        });
    }

    kj::Promise<void> finished(FinishedContext context) override
    {
        auto p = context.getParams();
        JobEvent event{JobEvent::Finished};
        event.ok = p.getResult().getOk();
        event.message = toQString(p.getResult().getMessage());
        for (auto path : p.getCreated())
            event.created.append(toQString(path));
        send(std::move(event));
        return kj::READY_NOW;
    }

private:
    void send(JobEvent event)
    {
        m_connection->toGui([c = m_connection, job = m_job, event = std::move(event)] { c->deliverJob(job, event); });
    }

    FilesConnection *m_connection;
    quint64 m_job;
};

// --- GUI thread ---

FilesConnection::FilesConnection(const QString &socketPath, QObject *parent)
    : ServiceLink(socketPath, QStringLiteral("Maia.Files"), parent)
{
    // Nothing of a connection outlives it: jobs fail, subscriptions end (their owners subscribe
    // again when connected)
    connect(this, &ServiceLink::connectedChanged, this, [this] {
        if (!isConnected())
            failAll(QStringLiteral("The files service stopped"));
    });
    start();
}

FilesConnection::~FilesConnection()
{
    stop();
    if (s_instance == this)
        s_instance = nullptr;
}

FilesConnection *FilesConnection::instance()
{
    if (!s_instance) {
        // Lives as long as the application; its thread ends before the application object is gone
        s_instance = new FilesConnection(defaultSocketPath(), QCoreApplication::instance());
    }
    return s_instance;
}

QString FilesConnection::defaultSocketPath()
{
    return socketPathFor("MAIA_FILES_SOCKET", QStringLiteral("files"));
}

void FilesConnection::failAll(const QString &message)
{
    m_subscribers.clear();
    m_placesWatchers.clear();
    const auto jobs = std::exchange(m_jobs, {});
    JobEvent event{JobEvent::Finished};
    event.message = message;
    for (const Job &job : jobs) {
        if (job.context)
            job.callback(event);
    }
}

void FilesConnection::deliverDirectory(quint64 id, const DirectoryEvent &event)
{
    auto it = m_subscribers.constFind(id);
    if (it == m_subscribers.constEnd())
        return;
    if (!it->context) {
        unsubscribe(id);
        return;
    }
    // A copy: the callback may unsubscribe
    const DirectoryCallback callback = it->callback;
    callback(event);
}

void FilesConnection::deliverJob(quint64 id, const JobEvent &event)
{
    auto it = m_jobs.constFind(id);
    if (it == m_jobs.constEnd())
        return;
    const Job job = *it;
    if (event.type == JobEvent::Finished) {
        m_jobs.remove(id);
        post([this, id](kj::TaskSet &) { m_handles.erase(id); });
    }
    if (job.context)
        job.callback(event);
}

quint64 FilesConnection::subscribe(QObject *context, DirectoryCallback callback)
{
    const quint64 id = m_nextId++;
    m_subscribers.insert(id, {context, std::move(callback)});
    return id;
}

void FilesConnection::unsubscribe(quint64 id)
{
    if (id == 0 || (!m_subscribers.remove(id) && !m_placesWatchers.remove(id)))
        return;
    post([this, id](kj::TaskSet &) { m_handles.erase(id); });
}

void FilesConnection::info(QObject *context, std::function<void(const QString &)> done)
{
    post([this, ctx = QPointer<QObject>(context), done = std::move(done)](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        tasks.add(m_service->infoRequest().send().then([this, ctx, done](auto response) {
            const QString home = toQString(response.getHomePath());
            toGui([ctx, done, home] {
                if (ctx)
                    done(home);
            });
        }));
    });
}

void FilesConnection::places(QObject *context, std::function<void(const QList<PlaceData> &)> done)
{
    post([this, ctx = QPointer<QObject>(context), done = std::move(done)](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        tasks.add(m_service->placesRequest().send().then([this, ctx, done](auto response) {
            QList<PlaceData> list = readPlaces(response.getPlaces());
            toGui([ctx, done, list = std::move(list)] {
                if (ctx)
                    done(list);
            });
        }));
    });
}

void FilesConnection::drives(QObject *context, std::function<void(const QList<DriveData> &)> done)
{
    post([this, ctx = QPointer<QObject>(context), done = std::move(done)](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        tasks.add(m_service->drivesRequest().send().then([this, ctx, done](auto response) {
            QList<DriveData> list;
            for (auto d : response.getDrives()) {
                list.append({toQString(d.getName()), toQString(d.getMountPoint()), toQString(d.getDevice()),
                             toQString(d.getFsType()), d.getTotal(), d.getFree(), d.getRemovable(), d.getIsRoot()});
            }
            toGui([ctx, done, list = std::move(list)] {
                if (ctx)
                    done(list);
            });
        }));
    });
}

void FilesConnection::recent(int limit, QObject *context, std::function<void(const QList<FileEntry> &)> done)
{
    post([this, limit, ctx = QPointer<QObject>(context), done = std::move(done)](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        auto request = m_service->recentRequest();
        request.setLimit(quint32(qMax(1, limit)));
        tasks.add(request.send().then([this, ctx, done](auto response) {
            QList<FileEntry> list = readEntries(response.getEntries());
            toGui([ctx, done, list = std::move(list)] {
                if (ctx)
                    done(list);
            });
        }));
    });
}

void FilesConnection::stat(const QString &path, QObject *context, std::function<void(const FileEntry &, const QString &)> done)
{
    if (!isConnected()) {
        QTimer::singleShot(0, context, [done] { done({}, notRunning()); });
        return;
    }
    post([this, path, ctx = QPointer<QObject>(context), done = std::move(done)](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        auto request = m_service->statRequest();
        request.setPath(path.toUtf8().constData());
        tasks.add(request.send().then(
            [this, ctx, done](auto response) {
                const QString error = resultError(response.getResult());
                const FileEntry entry = error.isEmpty() ? readEntry(response.getEntry()) : FileEntry();
                toGui([ctx, done, entry, error] {
                    if (ctx)
                        done(entry, error);
                });
            },
            [this, ctx, done](kj::Exception &&e) {
                const QString error = QString::fromUtf8(e.getDescription().cStr());
                toGui([ctx, done, error] {
                    if (ctx)
                        done({}, error);
                });
            }));
    });
}

void FilesConnection::createFolder(const QString &parent, const QString &baseName, QObject *context,
                                   std::function<void(const QString &, const QString &)> done)
{
    if (!isConnected()) {
        QTimer::singleShot(0, context, [done] { done({}, notRunning()); });
        return;
    }
    post([this, parent, baseName, ctx = QPointer<QObject>(context), done = std::move(done)](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        auto request = m_service->createFolderRequest();
        request.setParent(parent.toUtf8().constData());
        request.setBaseName(baseName.toUtf8().constData());
        tasks.add(request.send().then(
            [this, ctx, done](auto response) {
                const QString error = resultError(response.getResult());
                const QString name = toQString(response.getName());
                toGui([ctx, done, name, error] {
                    if (ctx)
                        done(name, error);
                });
            },
            [this, ctx, done](kj::Exception &&e) {
                const QString error = QString::fromUtf8(e.getDescription().cStr());
                toGui([ctx, done, error] {
                    if (ctx)
                        done({}, error);
                });
            }));
    });
}

void FilesConnection::rename(const QString &parent, const QString &oldName, const QString &newName, QObject *context,
                             std::function<void(const QString &)> done)
{
    if (!isConnected()) {
        QTimer::singleShot(0, context, [done] { done(notRunning()); });
        return;
    }
    post([this, parent, oldName, newName, ctx = QPointer<QObject>(context), done = std::move(done)](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        auto request = m_service->renameRequest();
        request.setParent(parent.toUtf8().constData());
        request.setOldName(oldName.toUtf8().constData());
        request.setNewName(newName.toUtf8().constData());
        tasks.add(request.send().then(
            [this, ctx, done](auto response) {
                const QString error = resultError(response.getResult());
                toGui([ctx, done, error] {
                    if (ctx)
                        done(error);
                });
            },
            [this, ctx, done](kj::Exception &&e) {
                const QString error = QString::fromUtf8(e.getDescription().cStr());
                toGui([ctx, done, error] {
                    if (ctx)
                        done(error);
                });
            }));
    });
}

quint64 FilesConnection::watchDirectory(const QString &path, QObject *context, DirectoryCallback callback)
{
    const quint64 id = subscribe(context, std::move(callback));
    post([this, id, path](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        auto request = m_service->watchDirectoryRequest();
        request.setPath(path.toUtf8().constData());
        request.setListener(kj::heap<DirectoryListenerImpl>(this, id));
        auto promise = request.send();
        m_handles.insert_or_assign(id, promise.getSubscription());
        tasks.add(promise.ignoreResult());
    });
    return id;
}

quint64 FilesConnection::search(const QString &path, const QString &query, QObject *context, DirectoryCallback callback)
{
    const quint64 id = subscribe(context, std::move(callback));
    post([this, id, path, query](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        auto request = m_service->searchRequest();
        request.setPath(path.toUtf8().constData());
        request.setQuery(query.toUtf8().constData());
        request.setListener(kj::heap<DirectoryListenerImpl>(this, id));
        auto promise = request.send();
        m_handles.insert_or_assign(id, promise.getSubscription());
        tasks.add(promise.ignoreResult());
    });
    return id;
}

quint64 FilesConnection::watchTrash(QObject *context, DirectoryCallback callback)
{
    const quint64 id = subscribe(context, std::move(callback));
    post([this, id](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        auto request = m_service->watchTrashRequest();
        request.setListener(kj::heap<TrashListenerImpl>(this, id));
        auto promise = request.send();
        m_handles.insert_or_assign(id, promise.getSubscription());
        tasks.add(promise.ignoreResult());
    });
    return id;
}

quint64 FilesConnection::watchPlaces(QObject *context, PlacesCallback callback)
{
    const quint64 id = m_nextId++;
    m_placesWatchers.insert(id, {context, std::move(callback)});
    post([this, id](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        auto request = m_service->watchPlacesRequest();
        request.setListener(kj::heap<PlacesListenerImpl>(this, id));
        auto promise = request.send();
        m_handles.insert_or_assign(id, promise.getSubscription());
        tasks.add(promise.ignoreResult());
    });
    return id;
}

void FilesConnection::deliverPlaces(quint64 id, const QList<PlaceData> &places, const QList<BookmarkData> &bookmarks)
{
    auto it = m_placesWatchers.constFind(id);
    if (it == m_placesWatchers.constEnd())
        return;
    if (!it->context) {
        unsubscribe(id);
        return;
    }
    const PlacesCallback callback = it->callback;
    callback(places, bookmarks);
}

void FilesConnection::resultRequest(QObject *context, Done done, std::function<kj::Promise<QString>()> send)
{
    if (!isConnected()) {
        QTimer::singleShot(0, context, [done] { done(notRunning()); });
        return;
    }
    post([this, ctx = QPointer<QObject>(context), done = std::move(done), send = std::move(send)](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        tasks.add(send().then(
            [this, ctx, done](QString error) {
                toGui([ctx, done, error] {
                    if (ctx)
                        done(error);
                });
            },
            [this, ctx, done](kj::Exception &&e) {
                const QString error = QString::fromUtf8(e.getDescription().cStr());
                toGui([ctx, done, error] {
                    if (ctx)
                        done(error);
                });
            }));
    });
}

void FilesConnection::addBookmark(const QString &path, const QString &name, const QString &before, QObject *context, Done done)
{
    resultRequest(context, std::move(done), [this, path, name, before] {
        auto request = m_service->addBookmarkRequest();
        request.setPath(path.toUtf8().constData());
        request.setName(name.toUtf8().constData());
        request.setBefore(before.toUtf8().constData());
        return request.send().then([](auto response) { return resultError(response.getResult()); });
    });
}

void FilesConnection::removeBookmark(const QString &id, QObject *context, Done done)
{
    resultRequest(context, std::move(done), [this, id] {
        auto request = m_service->removeBookmarkRequest();
        request.setId(id.toUtf8().constData());
        return request.send().then([](auto response) { return resultError(response.getResult()); });
    });
}

void FilesConnection::renameBookmark(const QString &id, const QString &name, QObject *context, Done done)
{
    resultRequest(context, std::move(done), [this, id, name] {
        auto request = m_service->renameBookmarkRequest();
        request.setId(id.toUtf8().constData());
        request.setName(name.toUtf8().constData());
        return request.send().then([](auto response) { return resultError(response.getResult()); });
    });
}

void FilesConnection::moveBookmark(const QString &id, const QString &before, QObject *context, Done done)
{
    resultRequest(context, std::move(done), [this, id, before] {
        auto request = m_service->moveBookmarkRequest();
        request.setId(id.toUtf8().constData());
        request.setBefore(before.toUtf8().constData());
        return request.send().then([](auto response) { return resultError(response.getResult()); });
    });
}

void FilesConnection::setPlaceHidden(const QString &path, bool hidden, QObject *context, Done done)
{
    resultRequest(context, std::move(done), [this, path, hidden] {
        auto request = m_service->setPlaceHiddenRequest();
        request.setPath(path.toUtf8().constData());
        request.setHidden(hidden);
        return request.send().then([](auto response) { return resultError(response.getResult()); });
    });
}

quint64 FilesConnection::startJob(JobKind kind, const QStringList &items, const QString &destination, int policy,
                                  QObject *context, JobCallback callback)
{
    const quint64 id = m_nextId++;
    m_jobs.insert(id, {context, std::move(callback)});
    if (!isConnected()) {
        QTimer::singleShot(0, this, [this, id] {
            JobEvent event{JobEvent::Finished};
            event.message = notRunning();
            deliverJob(id, event);
        });
        return id;
    }
    post([this, id, kind, items, destination, policy](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        auto listener = kj::heap<JobListenerImpl>(this, id);
        auto sent = [&](auto request) {
            request.setListener(kj::mv(listener));
            auto promise = request.send();
            m_handles.insert_or_assign(id, promise.getJob());
            // A request the service refuses at once (a relative path): the job ends here
            tasks.add(promise.then([](auto) {}, [this, id](kj::Exception &&e) {
                JobEvent event{JobEvent::Finished};
                event.message = QString::fromUtf8(e.getDescription().cStr());
                toGui([this, id, event] { deliverJob(id, event); });
            }));
        };
        switch (kind) {
        case JobKind::Copy:
        case JobKind::Move: {
            auto request = m_service->transferRequest();
            setTexts(request.initSources(items.size()), items);
            request.setDestination(destination.toUtf8().constData());
            request.setMode(kind == JobKind::Move ? C::TransferMode::MOVE : C::TransferMode::COPY);
            request.setConflicts(C::ConflictPolicy(policy));
            sent(kj::mv(request));
            break;
        }
        case JobKind::Trash: {
            auto request = m_service->trashRequest();
            setTexts(request.initPaths(items.size()), items);
            sent(kj::mv(request));
            break;
        }
        case JobKind::Restore: {
            auto request = m_service->restoreRequest();
            setTexts(request.initIds(items.size()), items);
            sent(kj::mv(request));
            break;
        }
        case JobKind::Purge: {
            auto request = m_service->purgeRequest();
            setTexts(request.initIds(items.size()), items);
            sent(kj::mv(request));
            break;
        }
        case JobKind::EmptyTrash:
            sent(m_service->emptyTrashRequest());
            break;
        }
    });
    return id;
}

void FilesConnection::answerConflict(quint64 job, quint64 question, int choice, bool forAll)
{
    post([this, job, question, choice, forAll](kj::TaskSet &) {
        auto it = m_questions.find({job, question});
        if (it == m_questions.end())
            return;
        it->second->fulfill({choice, forAll});
        m_questions.erase(it);
    });
}

void FilesConnection::cancelJob(quint64 job)
{
    if (!m_jobs.contains(job))
        return;
    post([this, job](kj::TaskSet &) {
        // A question that waits is answered "cancel"; dropping the handle stops the rest. The
        // service still tells the end (finished, "Cancelled").
        for (auto it = m_questions.begin(); it != m_questions.end();) {
            if (it->first.first == job) {
                it->second->fulfill({int(C::ConflictChoice::CANCEL), true});
                it = m_questions.erase(it);
            } else {
                ++it;
            }
        }
        m_handles.erase(job);
    });
}

// --- KJ thread ---

void FilesConnection::connected(capnp::Capability::Client bootstrap, kj::TaskSet &)
{
    m_service = bootstrap.castAs<C::FileService>();
}

void FilesConnection::disconnected()
{
    m_questions.clear();
    m_handles.clear();
    m_service.reset();
}

} // namespace MaiaFiles
