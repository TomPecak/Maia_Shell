#include "Files.h"

#include "FilesConnection.h"

#include <QJSEngine>
#include <QQmlEngine>
#include <QTimer>

namespace MaiaFiles {

namespace {

// How long a finished job stays for bindings that show its result
constexpr int FinishedJobLifetimeMs = 60 * 1000;

int policyOf(const QString &conflicts)
{
    if (conflicts == QLatin1String("replace"))
        return 1;
    if (conflicts == QLatin1String("skip"))
        return 2;
    if (conflicts == QLatin1String("keepBoth"))
        return 3;
    return 0; // ask
}

} // namespace

Files::Files(QObject *parent)
    : QObject(parent)
{
    FilesConnection *connection = FilesConnection::instance();
    connect(connection, &ServiceLink::connectedChanged, this, [this] {
        if (FilesConnection::instance()->isConnected())
            loadAll();
        Q_EMIT connectedChanged();
    });
    if (connection->isConnected())
        loadAll();
}

Files::~Files() = default;

Files *Files::create(QQmlEngine *, QJSEngine *)
{
    // One per engine; QML owns it
    return new Files;
}

bool Files::connected() const
{
    return FilesConnection::instance()->isConnected();
}

QList<QObject *> Files::jobs() const
{
    QList<QObject *> list;
    list.reserve(m_jobs.size());
    for (FileJob *job : m_jobs)
        list.append(job);
    return list;
}

void Files::loadAll()
{
    FilesConnection::instance()->info(this, [this](const QString &home) {
        if (m_homePath == home)
            return;
        m_homePath = home;
        Q_EMIT homePathChanged();
    });
    // Places and bookmarks live (the subscription ends with the connection: again on a new one)
    m_placesWatch = FilesConnection::instance()->watchPlaces(this, [this](const QList<PlaceData> &places, const QList<BookmarkData> &bookmarks) {
        QVariantList placeList;
        for (const PlaceData &place : places)
            placeList.append(place.toMap());
        QVariantList bookmarkList;
        for (const BookmarkData &bookmark : bookmarks)
            bookmarkList.append(bookmark.toMap());
        if (placeList != m_places) {
            m_places = placeList;
            Q_EMIT placesChanged();
        }
        if (bookmarkList != m_bookmarks) {
            m_bookmarks = bookmarkList;
            Q_EMIT bookmarksChanged();
        }
    });
    refreshDrives();
    if (m_recentLimit > 0)
        refreshRecent(m_recentLimit);
}

void Files::refreshPlaces()
{
    FilesConnection::instance()->places(this, [this](const QList<PlaceData> &places) {
        QVariantList list;
        for (const PlaceData &place : places)
            list.append(place.toMap());
        if (list == m_places)
            return;
        m_places = list;
        Q_EMIT placesChanged();
    });
}

void Files::refreshDrives()
{
    FilesConnection::instance()->drives(this, [this](const QList<DriveData> &drives) {
        QVariantList list;
        for (const DriveData &drive : drives)
            list.append(drive.toMap());
        if (list == m_drives)
            return;
        m_drives = list;
        Q_EMIT drivesChanged();
    });
}

void Files::refreshRecent(int limit)
{
    m_recentLimit = limit;
    FilesConnection::instance()->recent(limit, this, [this](const QList<FileEntry> &entries) {
        QVariantList list;
        for (const FileEntry &entry : entries)
            list.append(entry.toMap());
        if (list == m_recent)
            return;
        m_recent = list;
        Q_EMIT recentChanged();
    });
}

void Files::call(const JsFunction &callback, const QJSValueList &arguments)
{
    if (!callback.isCallable())
        return;
    const QJSValue result = callback.call(arguments);
    if (result.isError())
        qWarning().noquote() << "[Maia.Files] callback:" << result.toString();
}

void Files::stat(const QString &path, const QJSValue &callback)
{
    FilesConnection::instance()->stat(path, this, [this, callback = JsFunction(callback)](const FileEntry &entry, const QString &error) {
        QJSEngine *engine = qjsEngine(this);
        if (!engine)
            return;
        call(callback, {error.isEmpty() ? engine->toScriptValue(entry.toMap()) : QJSValue(QJSValue::NullValue), error});
    });
}

void Files::createFolder(const QString &parent, const QString &baseName, const QJSValue &callback)
{
    FilesConnection::instance()->createFolder(parent, baseName, this, [this, callback = JsFunction(callback)](const QString &name, const QString &error) {
        call(callback, {name, error});
    });
}

void Files::rename(const QString &parent, const QString &oldName, const QString &newName, const QJSValue &callback)
{
    FilesConnection::instance()->rename(parent, oldName, newName, this, [this, callback = JsFunction(callback)](const QString &error) {
        call(callback, {error});
    });
}

void Files::addBookmark(const QString &path, const QString &name, const QString &before, const QJSValue &callback)
{
    FilesConnection::instance()->addBookmark(path, name, before, this, [this, callback = JsFunction(callback)](const QString &error) { call(callback, {error}); });
}

void Files::removeBookmark(const QString &id, const QJSValue &callback)
{
    FilesConnection::instance()->removeBookmark(id, this, [this, callback = JsFunction(callback)](const QString &error) { call(callback, {error}); });
}

void Files::renameBookmark(const QString &id, const QString &name, const QJSValue &callback)
{
    FilesConnection::instance()->renameBookmark(id, name, this, [this, callback = JsFunction(callback)](const QString &error) { call(callback, {error}); });
}

void Files::moveBookmark(const QString &id, const QString &before, const QJSValue &callback)
{
    FilesConnection::instance()->moveBookmark(id, before, this, [this, callback = JsFunction(callback)](const QString &error) { call(callback, {error}); });
}

void Files::setPlaceHidden(const QString &path, bool hidden, const QJSValue &callback)
{
    FilesConnection::instance()->setPlaceHidden(path, hidden, this, [this, callback = JsFunction(callback)](const QString &error) { call(callback, {error}); });
}

QVariantMap Files::bookmarkOf(const QString &path) const
{
    for (const QVariant &bookmark : m_bookmarks) {
        const QVariantMap map = bookmark.toMap();
        if (map.value(QStringLiteral("path")).toString() == path)
            return map;
    }
    return {};
}

FileJob *Files::startJob(FileJob::Kind kind, const QStringList &items, const QString &destination, const QString &conflicts)
{
    auto *job = new FileJob(kind, items, destination, this);
    QQmlEngine::setObjectOwnership(job, QQmlEngine::CppOwnership);
    m_jobs.append(job);
    connect(job, &FileJob::finished, this, [this, job] {
        m_jobs.removeOne(job);
        Q_EMIT jobsChanged();
        Q_EMIT jobFinished(job);
        QTimer::singleShot(FinishedJobLifetimeMs, job, &QObject::deleteLater);
    });
    Q_EMIT jobsChanged();
    job->start(policyOf(conflicts));
    return job;
}

FileJob *Files::copy(const QStringList &sources, const QString &destination, const QString &conflicts)
{
    return startJob(FileJob::Copy, sources, destination, conflicts);
}

FileJob *Files::move(const QStringList &sources, const QString &destination, const QString &conflicts)
{
    return startJob(FileJob::Move, sources, destination, conflicts);
}

FileJob *Files::trash(const QStringList &paths)
{
    return startJob(FileJob::Trash, paths, {}, {});
}

FileJob *Files::restore(const QStringList &ids)
{
    return startJob(FileJob::Restore, ids, {}, {});
}

FileJob *Files::purge(const QStringList &ids)
{
    return startJob(FileJob::Purge, ids, {}, {});
}

FileJob *Files::emptyTrash()
{
    return startJob(FileJob::EmptyTrash, {}, {}, {});
}

QString Files::parentPath(const QString &path) const
{
    if (path.isEmpty() || path == QLatin1String("/") || !path.startsWith(QLatin1Char('/')))
        return {};
    QString clean = path;
    while (clean.size() > 1 && clean.endsWith(QLatin1Char('/')))
        clean.chop(1);
    const int slash = clean.lastIndexOf(QLatin1Char('/'));
    return slash <= 0 ? QStringLiteral("/") : clean.left(slash);
}

QString Files::joinPath(const QString &folder, const QString &name) const
{
    return MaiaFiles::joinPath(folder, name);
}

QString Files::fileName(const QString &path) const
{
    QString clean = path;
    while (clean.size() > 1 && clean.endsWith(QLatin1Char('/')))
        clean.chop(1);
    return clean == QLatin1String("/") ? clean : clean.mid(clean.lastIndexOf(QLatin1Char('/')) + 1);
}

bool Files::isWithin(const QString &path, const QString &folder) const
{
    if (folder.isEmpty())
        return false;
    if (path == folder || folder == QLatin1String("/"))
        return path.startsWith(QLatin1Char('/'));
    return path.startsWith(folder.endsWith(QLatin1Char('/')) ? folder : folder + QLatin1Char('/'));
}

} // namespace MaiaFiles
