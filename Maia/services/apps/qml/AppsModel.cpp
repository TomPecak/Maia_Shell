#include "AppsModel.h"

#include "AppCatalog.h"

#include <QSet>

#include <algorithm>

namespace MaiaApps {

namespace {

// More changes than this at once (rows away, runs of new rows, rows moved: a new order of most of
// them): a reset is cheaper, for the model and for a view, than so many small changes
constexpr int kMaxChanges = 64;

// Runs of rows for which `in` is false
template<typename In>
int runsOutside(const QList<int> &rows, In in)
{
    int runs = 0;
    bool inRun = false;
    for (const int row : rows) {
        const bool outside = !in(row);
        runs += outside && !inRun;
        inRun = outside;
    }
    return runs;
}

// How many moves turn `from` into the order of `to` (the same values), one row at a time to its
// place; stops counting past `limit`
int movesNeeded(QList<int> from, const QList<int> &to, int limit)
{
    int moves = 0;
    for (qsizetype i = 0; i < to.size(); ++i) {
        if (from.at(i) == to.at(i))
            continue;
        if (++moves > limit)
            break;
        from.move(from.indexOf(to.at(i), i + 1), i);
    }
    return moves;
}

} // namespace

AppsModel::AppsModel(QObject *parent)
    : QAbstractListModel(parent)
    , m_catalog(AppCatalog::empty())
{
    connect(AppsConnection::instance(), &AppsConnection::appsChanged, this, &AppsModel::rebuild);
    rebuild();
}

AppsModel::~AppsModel() = default;

int AppsModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant AppsModel::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid))
        return {};
    const AppData &app = m_rows.at(index.row());
    switch (role) {
    case Qt::DisplayRole:
    case NameRole:
        return app.name;
    case IdRole:
        return app.id;
    case GenericNameRole:
        return app.genericName;
    case CommentRole:
        return app.comment;
    case IconRole:
        return app.icon;
    case CategoriesRole:
        return app.categories;
    case KeywordsRole:
        return app.keywords;
    case MimeTypesRole:
        return app.mimeTypes;
    case TerminalRole:
        return app.terminal;
    case NoDisplayRole:
        return app.noDisplay;
    case TakesFilesRole:
        return app.takesFiles;
    case OpensTypeRole:
        return !m_mimeType.isEmpty() && app.mimeTypes.contains(m_mimeType);
    }
    return {};
}

QHash<int, QByteArray> AppsModel::roleNames() const
{
    return {
        {IdRole, "id"},
        {NameRole, "name"},
        {GenericNameRole, "genericName"},
        {CommentRole, "comment"},
        {IconRole, "icon"},
        {CategoriesRole, "categories"},
        {KeywordsRole, "keywords"},
        {MimeTypesRole, "mimeTypes"},
        {TerminalRole, "terminal"},
        {NoDisplayRole, "noDisplay"},
        {TakesFilesRole, "takesFiles"},
        {OpensTypeRole, "opensType"},
    };
}

void AppsModel::setFilter(const QString &filter)
{
    if (m_filter == filter)
        return;
    m_filter = filter;
    rebuild();
    Q_EMIT filterChanged();
}

void AppsModel::setOnlyMatches(bool only)
{
    if (m_onlyMatches == only)
        return;
    m_onlyMatches = only;
    rebuild();
    Q_EMIT filterChanged();
}

void AppsModel::setShowHidden(bool show)
{
    if (m_showHidden == show)
        return;
    m_showHidden = show;
    rebuild();
    Q_EMIT filterChanged();
}

void AppsModel::setMimeType(const QString &mimeType)
{
    if (m_mimeType == mimeType)
        return;
    m_mimeType = mimeType;
    rebuild();
    Q_EMIT filterChanged();
}

QList<int> AppsModel::rows(const AppCatalog &catalog) const
{
    const AppCatalog::Query query = AppCatalog::query(m_filter);
    if (query.isEmpty() && m_onlyMatches)
        return {};

    struct Hit {
        bool opens;
        int rank;
        qsizetype length;
        int index;
    };
    QList<Hit> hits;
    hits.reserve(catalog.size());
    for (int i = 0; i < catalog.size(); ++i) {
        const AppData &app = catalog.at(i);
        if (app.noDisplay && !m_showHidden)
            continue;
        const int rank = catalog.rank(i, query);
        if (rank < 0)
            continue;
        const bool opens = !m_mimeType.isEmpty() && app.mimeTypes.contains(m_mimeType);
        // Among equal matches the shorter name first: the text typed covers more of it
        hits.append({opens, rank, query.isEmpty() ? 0 : app.name.size(), i});
    }
    // The catalog's order is by name: the index decides last
    if (!query.isEmpty() || !m_mimeType.isEmpty()) {
        std::sort(hits.begin(), hits.end(), [](const Hit &a, const Hit &b) {
            if (a.opens != b.opens)
                return a.opens;
            if (a.rank != b.rank)
                return a.rank < b.rank;
            if (a.length != b.length)
                return a.length < b.length;
            return a.index < b.index;
        });
    }

    QList<int> out;
    out.reserve(hits.size());
    for (const Hit &hit : std::as_const(hits))
        out.append(hit.index);
    return out;
}

void AppsModel::rebuild()
{
    const std::shared_ptr<const AppCatalog> catalog = AppsConnection::instance()->catalog();
    apply(catalog, rows(*catalog));
}

void AppsModel::apply(const std::shared_ptr<const AppCatalog> &catalog, const QList<int> &next)
{
    const bool sameCatalog = catalog == m_catalog;
    if (sameCatalog && next == m_indices)
        return;
    const qsizetype before = m_rows.size();

    // The rows now, as indices of the new catalog (-1: gone from it)
    QList<int> now = m_indices;
    if (!sameCatalog) {
        for (qsizetype i = 0; i < now.size(); ++i)
            now[i] = catalog->indexOf(m_rows.at(i).id);
    }
    // Where each application goes (-1: not shown), and which ones are shown now
    std::vector<int> place(catalog->size(), -1);
    for (qsizetype i = 0; i < next.size(); ++i)
        place[next.at(i)] = int(i);
    std::vector<bool> shown(catalog->size(), false);
    for (const int index : std::as_const(now)) {
        if (index >= 0)
            shown[index] = true;
    }
    auto stays = [&place](int index) { return index >= 0 && place[index] >= 0; };
    auto wasShown = [&shown](int index) { return bool(shown[index]); };

    // The rows that stay, in their order now and in the new one
    QList<int> staying;
    for (const int index : std::as_const(now)) {
        if (stays(index))
            staying.append(index);
    }
    QList<int> stayingNext;
    for (const int index : next) {
        if (shown[index])
            stayingNext.append(index);
    }

    const int changes = runsOutside(now, stays) + runsOutside(next, wasShown);
    if (changes > kMaxChanges || changes + movesNeeded(staying, stayingNext, kMaxChanges - changes) > kMaxChanges) {
        beginResetModel();
        m_rows.clear();
        m_rows.reserve(next.size());
        for (const int index : next)
            m_rows.append(catalog->at(index));
        m_indices = next;
        m_catalog = catalog;
        endResetModel();
    } else {
        // Away: runs of rows from the end, so that the rows before keep their numbers
        for (qsizetype i = now.size() - 1; i >= 0;) {
            if (stays(now.at(i))) {
                --i;
                continue;
            }
            const qsizetype last = i;
            while (i >= 0 && !stays(now.at(i)))
                --i;
            beginRemoveRows({}, int(i + 1), int(last));
            m_rows.remove(i + 1, last - i);
            now.remove(i + 1, last - i);
            endRemoveRows();
        }

        // Row by row into the new order: there already, moved to its place, or new (a run of
        // new ones at once)
        for (qsizetype i = 0; i < next.size(); ++i) {
            const int want = next.at(i);
            if (shown[want]) {
                if (now.at(i) != want) {
                    const qsizetype from = now.indexOf(want, i + 1);
                    beginMoveRows({}, int(from), int(from), {}, int(i));
                    m_rows.move(from, i);
                    now.move(from, i);
                    endMoveRows();
                }
                // The same application, changed (another icon, a translation)
                if (!sameCatalog && m_rows.at(i) != catalog->at(want)) {
                    m_rows[i] = catalog->at(want);
                    Q_EMIT dataChanged(index(int(i)), index(int(i)));
                }
                continue;
            }
            qsizetype end = i + 1;
            while (end < next.size() && !shown[next.at(end)])
                ++end;
            // The run at once: rows inserted one by one would move all the rows after them each time
            QList<AppData> rows;
            rows.reserve(m_rows.size() + end - i);
            rows.append(m_rows.first(i));
            for (qsizetype k = i; k < end; ++k)
                rows.append(catalog->at(next.at(k)));
            rows.append(m_rows.sliced(i));
            beginInsertRows({}, int(i), int(end - 1));
            m_rows = std::move(rows);
            now = now.first(i) + next.mid(i, end - i) + now.sliced(i);
            endInsertRows();
            i = end - 1;
        }
        Q_ASSERT(now == next);
        m_indices = next;
        m_catalog = catalog;
    }

    if (m_rows.size() != before)
        Q_EMIT countChanged();
}

QVariantMap AppsModel::get(int row) const
{
    return row >= 0 && row < m_rows.size() ? m_rows.at(row).toMap() : QVariantMap();
}

int AppsModel::indexOf(const QString &id) const
{
    for (int i = 0; i < m_rows.size(); ++i) {
        if (m_rows.at(i).id == id)
            return i;
    }
    return -1;
}

} // namespace MaiaApps
