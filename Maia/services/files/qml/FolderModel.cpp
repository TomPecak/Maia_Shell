#include "FolderModel.h"

#include "FilesConnection.h"

#include <algorithm>

namespace MaiaFiles {

namespace {

// Changes of more entries than this are applied with one sort instead of row by row
constexpr int ManyEntries = 32;
// Batches after the first one are gathered for at most this long
constexpr int FlushIntervalMs = 100;
// Old rows stay at most this long while the new folder does not answer
constexpr int StaleTimeoutMs = 150;

// "Natural" order: any case, runs of digits as numbers (file2 < file10)
int naturalCompare(const QString &a, const QString &b)
{
    const qsizetype lengthA = a.size();
    const qsizetype lengthB = b.size();
    qsizetype i = 0;
    qsizetype j = 0;
    while (i < lengthA && j < lengthB) {
        const QChar ca = a.at(i);
        const QChar cb = b.at(j);
        if (ca.isDigit() && cb.isDigit()) {
            qsizetype endA = i;
            qsizetype endB = j;
            while (endA < lengthA && a.at(endA).isDigit())
                ++endA;
            while (endB < lengthB && b.at(endB).isDigit())
                ++endB;
            // Leading zeros left out; then the longer number is the bigger one
            qsizetype startA = i;
            qsizetype startB = j;
            while (startA < endA - 1 && a.at(startA) == QLatin1Char('0'))
                ++startA;
            while (startB < endB - 1 && b.at(startB) == QLatin1Char('0'))
                ++startB;
            const qsizetype digitsA = endA - startA;
            const qsizetype digitsB = endB - startB;
            if (digitsA != digitsB)
                return digitsA < digitsB ? -1 : 1;
            for (qsizetype k = 0; k < digitsA; ++k) {
                const QChar da = a.at(startA + k);
                const QChar db = b.at(startB + k);
                if (da != db)
                    return da < db ? -1 : 1;
            }
            i = endA;
            j = endB;
            continue;
        }
        const QChar fa = ca.toCaseFolded();
        const QChar fb = cb.toCaseFolded();
        if (fa != fb)
            return fa < fb ? -1 : 1;
        ++i;
        ++j;
    }
    if (lengthA - i != lengthB - j)
        return (lengthA - i) < (lengthB - j) ? -1 : 1;
    return QString::compare(a, b); // the same letters in another case: a fixed order
}

template<typename T>
int compareValues(T a, T b)
{
    return a < b ? -1 : a > b ? 1 : 0;
}

} // namespace

FolderModel::FolderModel(QObject *parent)
    : QAbstractListModel(parent)
{
    m_flushTimer.setSingleShot(true);
    connect(&m_flushTimer, &QTimer::timeout, this, &FolderModel::flushPending);
    m_staleTimer.setSingleShot(true);
    m_staleTimer.setInterval(StaleTimeoutMs);
    connect(&m_staleTimer, &QTimer::timeout, this, [this] {
        // The data is late: an empty view that shows loading instead of the old folder
        if (m_replacing)
            clearContent();
    });
    connect(FilesConnection::instance(), &ServiceLink::connectedChanged, this, [this] {
        // The connection ended every subscription; a new one subscribes again
        m_subscription = 0;
        if (FilesConnection::instance()->isConnected())
            subscribe();
        else
            setLoading(false);
    });
}

FolderModel::~FolderModel()
{
    FilesConnection::instance()->unsubscribe(m_subscription);
}

int FolderModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant FolderModel::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() >= m_rows.size())
        return {};
    const FileEntry &e = m_rows.at(index.row());
    switch (role) {
    case NameRole:
        return e.name;
    case PathRole:
        return e.path();
    case IsDirRole:
        return e.isDir;
    case IsSymlinkRole:
        return e.isSymlink;
    case IsHiddenRole:
        return e.isHidden;
    case SizeRole:
        return double(e.size);
    case ModifiedRole:
        return double(e.modified);
    case MimeTypeRole:
        return e.mimeType;
    case TypeNameRole:
        return e.typeName;
    case IconNameRole:
        return e.iconName;
    case GenericIconNameRole:
        return e.genericIconName;
    case LocationRole:
        return e.location;
    case CanWriteRole:
        return e.canWrite;
    case IsExecutableRole:
        return e.isExecutable;
    case SymlinkTargetRole:
        return e.symlinkTarget;
    case TrashIdRole:
        return e.trashId;
    case OriginalPathRole:
        return e.originalPath;
    case DeletedRole:
        return double(e.deleted);
    case SelectedRole:
        return m_selected.contains(keyOf(e));
    }
    return {};
}

QHash<int, QByteArray> FolderModel::roleNames() const
{
    return {
        {NameRole, "name"},
        {PathRole, "path"},
        {IsDirRole, "isDir"},
        {IsSymlinkRole, "isSymlink"},
        {IsHiddenRole, "isHidden"},
        {SizeRole, "size"},
        {ModifiedRole, "modified"},
        {MimeTypeRole, "mimeType"},
        {TypeNameRole, "typeName"},
        {IconNameRole, "iconName"},
        {GenericIconNameRole, "genericIconName"},
        {LocationRole, "location"},
        {CanWriteRole, "canWrite"},
        {IsExecutableRole, "isExecutable"},
        {SymlinkTargetRole, "symlinkTarget"},
        {TrashIdRole, "trashId"},
        {OriginalPathRole, "originalPath"},
        {DeletedRole, "deleted"},
        {SelectedRole, "selected"},
    };
}

// --- Properties ---

void FolderModel::setPath(const QString &path)
{
    if (m_path == path)
        return;
    m_path = path;
    m_pendingSelection.clear();
    Q_EMIT pathChanged();
    subscribe();
}

void FolderModel::setQuery(const QString &query)
{
    if (m_query == query)
        return;
    m_query = query;
    Q_EMIT queryChanged();
    subscribe();
}

void FolderModel::setSortRole(SortRole role)
{
    if (m_sortRole == role)
        return;
    m_sortRole = role;
    Q_EMIT sortChanged();
    resort();
}

void FolderModel::setSortAscending(bool ascending)
{
    if (m_sortAscending == ascending)
        return;
    m_sortAscending = ascending;
    Q_EMIT sortChanged();
    resort();
}

void FolderModel::setFoldersFirst(bool first)
{
    if (m_foldersFirst == first)
        return;
    m_foldersFirst = first;
    Q_EMIT sortChanged();
    resort();
}

void FolderModel::setShowHidden(bool show)
{
    if (m_showHidden == show)
        return;
    m_showHidden = show;
    Q_EMIT filterChanged();
    rebuild();
}

void FolderModel::setNameFilter(const QString &filter)
{
    if (m_nameFilter == filter)
        return;
    m_nameFilter = filter;
    Q_EMIT filterChanged();
    rebuild();
}

void FolderModel::reload()
{
    subscribe();
}

void FolderModel::setLoading(bool loading)
{
    if (m_loading == loading)
        return;
    m_loading = loading;
    Q_EMIT loadingChanged();
}

void FolderModel::setError(const QString &error)
{
    if (m_error == error)
        return;
    m_error = error;
    Q_EMIT errorChanged();
}

void FolderModel::bumpRevision()
{
    ++m_revision;
    Q_EMIT revisionChanged();
}

// --- Subscription ---

void FolderModel::subscribe()
{
    FilesConnection *connection = FilesConnection::instance();
    connection->unsubscribe(m_subscription);
    m_subscription = 0;
    m_pending.clear();
    m_flushTimer.stop();
    m_firstFlushDone = false;
    setError({});

    if (m_path == QLatin1String("trash:"))
        m_kind = Kind::Trash;
    else if (!m_path.startsWith(QLatin1Char('/')))
        m_kind = Kind::Nothing;
    else
        m_kind = m_query.isEmpty() ? Kind::Folder : Kind::Search;

    if (m_kind == Kind::Nothing) {
        clearContent();
        setLoading(false);
        return;
    }
    if (!connection->isConnected()) {
        // Without the service the rows stay only while they are of this path
        if (m_contentPath != m_path || m_contentQuery != m_query)
            clearContent();
        setLoading(false);
        return;
    }

    setLoading(true);
    // The rows stay until the new ones come (no empty frame). The time runs from the first change,
    // so jumping quickly from folder to folder does not keep the old content forever.
    if (!m_replacing) {
        m_replacing = true;
        Q_EMIT contentChanged();
    }
    if (!m_staleTimer.isActive())
        m_staleTimer.start();

    auto callback = [this](const DirectoryEvent &event) { handle(event); };
    switch (m_kind) {
    case Kind::Trash:
        m_subscription = connection->watchTrash(this, callback);
        break;
    case Kind::Search:
        m_subscription = connection->search(m_path, m_query, this, callback);
        break;
    default:
        m_subscription = connection->watchDirectory(m_path, this, callback);
        break;
    }
}

void FolderModel::handle(const DirectoryEvent &event)
{
    switch (event.type) {
    case DirectoryEvent::Batch:
        m_pending += event.entries;
        if (!m_firstFlushDone)
            flushPending(); // the first batch at once
        else if (!m_flushTimer.isActive())
            m_flushTimer.start(FlushIntervalMs);
        break;
    case DirectoryEvent::Done:
        flushPending();
        if (m_replacing)
            replaceContent({}); // an empty folder
        setLoading(false);
        break;
    case DirectoryEvent::Added:
    case DirectoryEvent::Changed:
        addOrUpdate(event.entries);
        break;
    case DirectoryEvent::Removed:
        removeKeys(event.names);
        break;
    case DirectoryEvent::Failed:
        if (m_replacing)
            clearContent();
        setError(event.message);
        setLoading(false);
        break;
    }
}

void FolderModel::flushPending()
{
    m_flushTimer.stop();
    if (m_pending.isEmpty())
        return;
    m_firstFlushDone = true;
    const QList<FileEntry> pending = std::exchange(m_pending, {});
    if (m_replacing)
        replaceContent(pending);
    else
        addOrUpdate(pending);
}

// --- Keys, order, rows ---

QString FolderModel::keyOf(const FileEntry &entry) const
{
    switch (m_contentKind) {
    case Kind::Trash:
        return entry.trashId;
    case Kind::Search:
        return entry.path();
    default:
        return entry.name;
    }
}

bool FolderModel::visible(const FileEntry &entry) const
{
    if (entry.isHidden && !m_showHidden)
        return false;
    return m_nameFilter.isEmpty() || entry.name.contains(m_nameFilter, Qt::CaseInsensitive);
}

// A strict total order: two entries are never equal (the key decides at last)
bool FolderModel::lessThan(const FileEntry &a, const FileEntry &b) const
{
    if (m_foldersFirst && a.isDir != b.isDir)
        return a.isDir;
    int result = 0;
    switch (m_sortRole) {
    case Modified:
        result = compareValues(a.modified, b.modified);
        break;
    case Size:
        result = compareValues(a.size, b.size);
        break;
    case Type:
        result = QString::compare(a.typeName, b.typeName, Qt::CaseInsensitive);
        break;
    case Deleted:
        result = compareValues(a.deleted, b.deleted);
        break;
    case Name:
        break;
    }
    if (result == 0)
        result = naturalCompare(a.name, b.name);
    if (!m_sortAscending)
        result = -result;
    if (result == 0)
        result = QString::compare(keyOf(a), keyOf(b));
    return result < 0;
}

int FolderModel::insertPosition(const FileEntry &entry) const
{
    auto it = std::lower_bound(m_rows.cbegin(), m_rows.cend(), entry,
                               [this](const FileEntry &a, const FileEntry &b) { return lessThan(a, b); });
    return int(it - m_rows.cbegin());
}

// The row of an entry as it is stored (the rows are sorted by it); -1 when it is not shown
int FolderModel::rowOf(const FileEntry &stored) const
{
    if (!visible(stored))
        return -1;
    const int row = insertPosition(stored);
    if (row < m_rows.size() && keyOf(m_rows.at(row)) == keyOf(stored))
        return row;
    return -1;
}

int FolderModel::rowOfKey(const QString &key) const
{
    auto it = m_all.constFind(key);
    return it == m_all.constEnd() ? -1 : rowOf(*it);
}

void FolderModel::countHidden()
{
    int hidden = 0;
    if (!m_showHidden) {
        for (const FileEntry &entry : std::as_const(m_all))
            hidden += entry.isHidden ? 1 : 0;
    }
    m_hiddenCount = hidden;
}

// The whole content in one step: no frame is empty
void FolderModel::replaceContent(const QList<FileEntry> &entries)
{
    const bool sameContent = m_contentPath == m_path && m_contentQuery == m_query && m_contentKind == m_kind;
    beginResetModel();
    m_contentKind = m_kind;
    m_all.clear();
    m_all.reserve(entries.size());
    for (const FileEntry &entry : entries)
        m_all.insert(keyOf(entry), entry);
    m_rows.clear();
    m_rows.reserve(m_all.size());
    for (const FileEntry &entry : std::as_const(m_all)) {
        if (visible(entry))
            m_rows.append(entry);
    }
    std::sort(m_rows.begin(), m_rows.end(), [this](const FileEntry &a, const FileEntry &b) { return lessThan(a, b); });
    m_contentPath = m_path;
    m_contentQuery = m_query;
    m_replacing = false;
    // A reload of the same folder keeps what is selected and still there
    const QSet<QString> before = std::exchange(m_selected, {});
    if (sameContent) {
        for (const QString &key : before) {
            if (rowOfKey(key) >= 0)
                m_selected.insert(key);
        }
    }
    if (!m_selected.contains(m_anchor))
        m_anchor.clear();
    for (const FileEntry &entry : std::as_const(m_rows))
        takePendingSelection(entry);
    countHidden();
    endResetModel();
    m_staleTimer.stop();
    bumpRevision();
    Q_EMIT countChanged();
    Q_EMIT contentChanged();
    Q_EMIT selectionChanged();
}

void FolderModel::clearContent()
{
    m_staleTimer.stop();
    const bool hadRows = !m_all.isEmpty();
    if (hadRows) {
        beginResetModel();
        m_all.clear();
        m_rows.clear();
        endResetModel();
    }
    const bool changed = hadRows || m_replacing || m_contentPath != m_path || m_contentQuery != m_query;
    m_contentKind = m_kind;
    m_contentPath = m_path;
    m_contentQuery = m_query;
    m_replacing = false;
    m_hiddenCount = 0;
    const bool hadSelection = !m_selected.isEmpty();
    m_selected.clear();
    m_anchor.clear();
    if (changed) {
        bumpRevision();
        Q_EMIT countChanged();
        Q_EMIT contentChanged();
    }
    if (hadSelection)
        Q_EMIT selectionChanged();
}

// Another filter: the rows again (the selection keeps only what is still shown)
void FolderModel::rebuild()
{
    beginResetModel();
    m_rows.clear();
    for (const FileEntry &entry : std::as_const(m_all)) {
        if (visible(entry))
            m_rows.append(entry);
    }
    std::sort(m_rows.begin(), m_rows.end(), [this](const FileEntry &a, const FileEntry &b) { return lessThan(a, b); });
    const int selected = int(m_selected.size());
    m_selected.removeIf([this](const QString &key) { return rowOfKey(key) < 0; });
    countHidden();
    endResetModel();
    bumpRevision();
    Q_EMIT countChanged();
    if (selected != m_selected.size())
        Q_EMIT selectionChanged();
}

// Another order without a reset: views keep their scroll position
void FolderModel::resort()
{
    if (m_rows.isEmpty())
        return;
    Q_EMIT layoutAboutToBeChanged();
    const QModelIndexList before = persistentIndexList();
    QList<QString> keys;
    keys.reserve(before.size());
    for (const QModelIndex &index : before)
        keys.append(keyOf(m_rows.at(index.row())));
    std::sort(m_rows.begin(), m_rows.end(), [this](const FileEntry &a, const FileEntry &b) { return lessThan(a, b); });
    QModelIndexList after;
    after.reserve(before.size());
    for (const QString &key : std::as_const(keys))
        after.append(index(rowOfKey(key)));
    changePersistentIndexList(before, after);
    Q_EMIT layoutChanged();
    bumpRevision();
}

void FolderModel::addOrUpdate(const QList<FileEntry> &entries)
{
    // What is there already (a size, a time; an "added" heard twice) changes in place
    QList<FileEntry> fresh;
    for (const FileEntry &entry : entries) {
        if (!updateEntry(entry))
            fresh.append(entry);
    }
    QStringList added;
    if (fresh.size() > ManyEntries) {
        QList<FileEntry> shown;
        for (const FileEntry &entry : std::as_const(fresh)) {
            m_all.insert(keyOf(entry), entry);
            if (visible(entry))
                shown.append(entry);
        }
        if (!shown.isEmpty()) {
            const int first = int(m_rows.size());
            beginInsertRows({}, first, first + int(shown.size()) - 1);
            m_rows += shown;
            endInsertRows();
            resort();
        }
    } else {
        for (const FileEntry &entry : std::as_const(fresh)) {
            m_all.insert(keyOf(entry), entry);
            if (!visible(entry))
                continue;
            const int row = insertPosition(entry);
            beginInsertRows({}, row, row);
            m_rows.insert(row, entry);
            endInsertRows();
        }
    }
    bool selected = false;
    for (const FileEntry &entry : std::as_const(fresh)) {
        added.append(entry.path());
        if (m_pendingSelection.contains(entry.path())) {
            takePendingSelection(entry);
            selected = true;
        }
    }
    countHidden();
    bumpRevision();
    Q_EMIT countChanged();
    if (selected)
        selectionDone();
    if (!added.isEmpty() && m_firstFlushDone)
        Q_EMIT entriesAdded(added);
}

// Changes an entry that is there, without removing its row: dataChanged, and one move when the
// change moves it in the order (sorted by size or time). false when there is no such entry yet.
bool FolderModel::updateEntry(const FileEntry &entry)
{
    const QString key = keyOf(entry);
    auto stored = m_all.find(key);
    if (stored == m_all.end())
        return false;
    const int row = rowOf(*stored);
    *stored = entry;
    const bool shown = visible(entry);

    if (row < 0) {
        if (shown) {
            const int target = insertPosition(entry);
            beginInsertRows({}, target, target);
            m_rows.insert(target, entry);
            endInsertRows();
        }
        return true;
    }
    if (!shown) {
        beginRemoveRows({}, row, row);
        m_rows.removeAt(row);
        endRemoveRows();
        if (m_selected.remove(key))
            Q_EMIT selectionChanged();
        return true;
    }

    // Still between its neighbours?
    const int last = int(m_rows.size()) - 1;
    const bool inPlace = (row == 0 || lessThan(m_rows.at(row - 1), entry)) && (row == last || lessThan(entry, m_rows.at(row + 1)));
    if (inPlace) {
        m_rows[row] = entry;
        Q_EMIT dataChanged(index(row), index(row));
        return true;
    }
    // The target in the rows without this one
    m_rows.removeAt(row);
    const int target = insertPosition(entry);
    m_rows.insert(row, entry);
    if (target == row) {
        Q_EMIT dataChanged(index(row), index(row));
        return true;
    }
    // Qt wants the row "before which" in the old layout
    beginMoveRows({}, row, row, {}, target > row ? target + 1 : target);
    m_rows.move(row, target);
    endMoveRows();
    Q_EMIT dataChanged(index(target), index(target));
    return true;
}

void FolderModel::removeKeys(const QStringList &keys)
{
    QList<int> rows;
    bool selectionChangedNow = false;
    for (const QString &key : keys) {
        auto it = m_all.find(key);
        if (it == m_all.end())
            continue;
        const int row = rowOf(*it);
        if (row >= 0)
            rows.append(row);
        m_all.erase(it);
        selectionChangedNow |= m_selected.remove(key);
        if (m_anchor == key)
            m_anchor.clear();
    }
    // From the end, contiguous rows at once
    std::sort(rows.begin(), rows.end());
    int i = int(rows.size()) - 1;
    while (i >= 0) {
        int first = i;
        while (first > 0 && rows.at(first - 1) == rows.at(first) - 1)
            --first;
        beginRemoveRows({}, rows.at(first), rows.at(i));
        m_rows.remove(rows.at(first), rows.at(i) - rows.at(first) + 1);
        endRemoveRows();
        i = first - 1;
    }
    countHidden();
    bumpRevision();
    Q_EMIT countChanged();
    if (selectionChangedNow)
        Q_EMIT selectionChanged();
}

// --- Rows for QML ---

QVariantMap FolderModel::get(int row) const
{
    if (row < 0 || row >= m_rows.size())
        return {};
    QVariantMap map = m_rows.at(row).toMap();
    map.insert(QStringLiteral("selected"), m_selected.contains(keyOf(m_rows.at(row))));
    return map;
}

int FolderModel::indexOfName(const QString &name) const
{
    for (int row = 0; row < m_rows.size(); ++row) {
        if (m_rows.at(row).name == name)
            return row;
    }
    return -1;
}

int FolderModel::indexOfPath(const QString &path) const
{
    for (int row = 0; row < m_rows.size(); ++row) {
        if (m_rows.at(row).path() == path)
            return row;
    }
    return -1;
}

// --- Selection ---

void FolderModel::selectionDone(int first, int last)
{
    if (!m_rows.isEmpty()) {
        if (first < 0) {
            first = 0;
            last = int(m_rows.size()) - 1;
        }
        Q_EMIT dataChanged(index(first), index(last), {SelectedRole});
    }
    Q_EMIT selectionChanged();
}

void FolderModel::takePendingSelection(const FileEntry &entry)
{
    if (m_pendingSelection.remove(entry.path()))
        m_selected.insert(keyOf(entry));
}

double FolderModel::selectedSize() const
{
    double size = 0;
    for (const QString &key : m_selected) {
        auto it = m_all.constFind(key);
        if (it != m_all.constEnd() && !it->isDir)
            size += double(it->size);
    }
    return size;
}

QStringList FolderModel::selectedPaths() const
{
    QStringList paths;
    if (m_selected.isEmpty())
        return paths;
    paths.reserve(m_selected.size());
    for (const FileEntry &entry : m_rows) {
        if (m_selected.contains(keyOf(entry)))
            paths.append(entry.path());
    }
    return paths;
}

QVariantList FolderModel::selectedEntries() const
{
    QVariantList list;
    for (const FileEntry &entry : m_rows) {
        if (m_selected.contains(keyOf(entry)))
            list.append(entry.toMap());
    }
    return list;
}

QStringList FolderModel::selectedTrashIds() const
{
    QStringList ids;
    for (const FileEntry &entry : m_rows) {
        if (!entry.trashId.isEmpty() && m_selected.contains(keyOf(entry)))
            ids.append(entry.trashId);
    }
    return ids;
}

int FolderModel::anchorRow() const
{
    return m_anchor.isEmpty() ? -1 : rowOfKey(m_anchor);
}

bool FolderModel::isSelected(int row) const
{
    return row >= 0 && row < m_rows.size() && m_selected.contains(keyOf(m_rows.at(row)));
}

void FolderModel::select(int row, SelectionMode mode)
{
    if (row < 0 || row >= m_rows.size())
        return;
    const QString key = keyOf(m_rows.at(row));
    switch (mode) {
    case Replace:
        if (m_selected.size() == 1 && m_selected.contains(key) && m_anchor == key)
            return;
        m_selected = {key};
        m_anchor = key;
        selectionDone();
        break;
    case Toggle:
        if (!m_selected.remove(key))
            m_selected.insert(key);
        m_anchor = key;
        selectionDone(row, row);
        break;
    case Extend:
    case ExtendAdd: {
        const int anchor = anchorRow();
        if (anchor < 0) {
            select(row, mode == Extend ? Replace : Toggle);
            return;
        }
        if (mode == Extend)
            m_selected.clear();
        for (int r = qMin(anchor, row); r <= qMax(anchor, row); ++r)
            m_selected.insert(keyOf(m_rows.at(r)));
        selectionDone();
        break;
    }
    }
}

void FolderModel::selectRange(int from, int to, bool add)
{
    if (m_rows.isEmpty())
        return;
    from = qBound(0, from, int(m_rows.size()) - 1);
    to = qBound(0, to, int(m_rows.size()) - 1);
    if (!add)
        m_selected.clear();
    for (int r = qMin(from, to); r <= qMax(from, to); ++r)
        m_selected.insert(keyOf(m_rows.at(r)));
    m_anchor = keyOf(m_rows.at(from));
    selectionDone();
}

void FolderModel::selectAll()
{
    if (m_selected.size() == m_rows.size())
        return;
    for (const FileEntry &entry : std::as_const(m_rows))
        m_selected.insert(keyOf(entry));
    selectionDone();
}

void FolderModel::clearSelection()
{
    if (m_selected.isEmpty())
        return;
    m_selected.clear();
    m_anchor.clear();
    selectionDone();
}

void FolderModel::invertSelection()
{
    QSet<QString> inverted;
    for (const FileEntry &entry : std::as_const(m_rows)) {
        const QString key = keyOf(entry);
        if (!m_selected.contains(key))
            inverted.insert(key);
    }
    m_selected = std::move(inverted);
    if (!m_selected.contains(m_anchor))
        m_anchor.clear();
    selectionDone();
}

void FolderModel::selectPaths(const QStringList &paths)
{
    m_selected.clear();
    m_anchor.clear();
    m_pendingSelection.clear();
    for (const QString &path : paths) {
        const int row = indexOfPath(path);
        if (row >= 0) {
            m_selected.insert(keyOf(m_rows.at(row)));
            if (m_anchor.isEmpty())
                m_anchor = keyOf(m_rows.at(row));
        } else {
            m_pendingSelection.insert(path);
        }
    }
    selectionDone();
}

} // namespace MaiaFiles
