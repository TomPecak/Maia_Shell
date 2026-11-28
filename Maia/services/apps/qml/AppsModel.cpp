#include "AppsModel.h"

#include <algorithm>

namespace MaiaApps {

AppsModel::AppsModel(QObject *parent)
    : QAbstractListModel(parent)
{
    connect(AppsConnection::instance(), &AppsConnection::appsChanged, this, &AppsModel::rebuild);
    rebuild();
}

int AppsModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant AppsModel::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() >= m_rows.size())
        return {};
    const AppData &app = m_rows.at(index.row());
    switch (role) {
    case IdRole:
        return app.id;
    case NameRole:
        return app.name;
    case GenericNameRole:
        return app.genericName;
    case CommentRole:
        return app.comment;
    case IconRole:
        return app.icon;
    case CategoriesRole:
        return app.categories;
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
    Q_EMIT filterChanged();
    rebuild();
}

void AppsModel::setShowHidden(bool show)
{
    if (m_showHidden == show)
        return;
    m_showHidden = show;
    Q_EMIT filterChanged();
    rebuild();
}

void AppsModel::setMimeType(const QString &mimeType)
{
    if (m_mimeType == mimeType)
        return;
    m_mimeType = mimeType;
    Q_EMIT filterChanged();
    rebuild();
}

bool AppsModel::matches(const AppData &app) const
{
    if (app.noDisplay && !m_showHidden)
        return false;
    const QString text = m_filter.trimmed();
    if (text.isEmpty())
        return true;
    auto has = [&text](const QString &value) { return value.contains(text, Qt::CaseInsensitive); };
    return has(app.name) || has(app.genericName) || has(app.id) || std::any_of(app.keywords.cbegin(), app.keywords.cend(), has);
}

void AppsModel::rebuild()
{
    QList<AppData> rows;
    for (const AppData &app : AppsConnection::instance()->apps()) {
        if (matches(app))
            rows.append(app);
    }
    // The service sorts by name; the ones that open the type first, in that order
    if (!m_mimeType.isEmpty())
        std::stable_partition(rows.begin(), rows.end(), [this](const AppData &app) { return app.mimeTypes.contains(m_mimeType); });
    if (rows == m_rows)
        return;
    const bool countChanges = rows.size() != m_rows.size();
    beginResetModel();
    m_rows = std::move(rows);
    endResetModel();
    if (countChanges)
        Q_EMIT countChanged();
}

QVariantMap AppsModel::get(int row) const
{
    return row >= 0 && row < m_rows.size() ? m_rows.at(row).toMap() : QVariantMap();
}

} // namespace MaiaApps
