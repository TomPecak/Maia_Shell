#include "AutostartModel.h"

#include <QSet>

namespace MaiaAutostart {

namespace {

QString originName(EntryData::Origin origin)
{
    switch (origin) {
    case EntryData::Origin::User:
        return QStringLiteral("user");
    case EntryData::Origin::Changed:
        return QStringLiteral("changed");
    case EntryData::Origin::System:
        break;
    }
    return QStringLiteral("system");
}

} // namespace

AutostartModel::AutostartModel(QObject *parent)
    : QAbstractListModel(parent)
{
    connect(AutostartConnection::instance(), &AutostartConnection::entriesChanged, this, &AutostartModel::rebuild);
    rebuild();
}

int AutostartModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QHash<int, QByteArray> AutostartModel::roleNames() const
{
    return {
        {IdRole, "id"},
        {NameRole, "name"},
        {CommentRole, "comment"},
        {IconRole, "icon"},
        {CommandRole, "command"},
        {OriginRole, "origin"},
        {EnabledRole, "enabled"},
        {AppliesHereRole, "appliesHere"},
        {PartOfSessionRole, "partOfSession"},
        {ChangeableRole, "changeable"},
        {RemovableRole, "removable"},
        {BackgroundRole, "background"},
    };
}

QVariant AutostartModel::value(const EntryData &entry, int role) const
{
    switch (role) {
    case Qt::DisplayRole:
    case NameRole:
        return entry.name;
    case IdRole:
        return entry.id;
    case CommentRole:
        return entry.comment;
    case Qt::DecorationRole:
    case IconRole:
        return entry.icon;
    case CommandRole:
        return entry.command;
    case OriginRole:
        return originName(entry.origin);
    case EnabledRole:
        return entry.enabled;
    case AppliesHereRole:
        return entry.appliesHere;
    case PartOfSessionRole:
        return entry.partOfSession;
    case ChangeableRole:
        return !entry.partOfSession;
    case RemovableRole:
        return entry.origin == EntryData::Origin::User && !entry.partOfSession;
    case BackgroundRole:
        return entry.background;
    }
    return {};
}

QVariant AutostartModel::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid))
        return {};
    return value(m_rows.at(index.row()), role);
}

QVariantMap AutostartModel::get(int row) const
{
    if (row < 0 || row >= m_rows.size())
        return {};
    QVariantMap map;
    const auto names = roleNames();
    for (auto it = names.cbegin(); it != names.cend(); ++it)
        map.insert(QString::fromUtf8(it.value()), value(m_rows.at(row), it.key()));
    return map;
}

int AutostartModel::indexOf(const QString &id) const
{
    for (int row = 0; row < m_rows.size(); ++row) {
        if (m_rows.at(row).id == id)
            return row;
    }
    return -1;
}

void AutostartModel::setKind(Kind kind)
{
    if (m_kind == kind)
        return;
    m_kind = kind;
    rebuild();
    Q_EMIT filterChanged();
}

void AutostartModel::setShowSessionParts(bool show)
{
    if (m_showSessionParts == show)
        return;
    m_showSessionParts = show;
    rebuild();
    Q_EMIT filterChanged();
}

void AutostartModel::setShowOtherDesktops(bool show)
{
    if (m_showOtherDesktops == show)
        return;
    m_showOtherDesktops = show;
    rebuild();
    Q_EMIT filterChanged();
}

bool AutostartModel::shown(const EntryData &entry) const
{
    const bool ofKind = m_kind == AllKinds || (m_kind == BackgroundServices) == entry.background;
    return ofKind && (m_showSessionParts || !entry.partOfSession) && (m_showOtherDesktops || entry.appliesHere);
}

// Only the rows that change: a view keeps its delegates (a few dozen entries: plain searches)
void AutostartModel::rebuild()
{
    QList<EntryData> next;
    for (const EntryData &entry : AutostartConnection::instance()->entries()) {
        if (shown(entry))
            next.append(entry);
    }
    const int before = int(m_rows.size());

    QSet<QString> nextIds;
    nextIds.reserve(next.size());
    for (const EntryData &entry : std::as_const(next))
        nextIds.insert(entry.id);
    for (int row = int(m_rows.size()) - 1; row >= 0; --row) {
        if (!nextIds.contains(m_rows.at(row).id)) {
            beginRemoveRows({}, row, row);
            m_rows.removeAt(row);
            endRemoveRows();
        }
    }

    for (int row = 0; row < next.size(); ++row) {
        const EntryData &entry = next.at(row);
        if (row < m_rows.size() && m_rows.at(row).id == entry.id) {
            if (!(m_rows.at(row) == entry)) {
                m_rows[row] = entry;
                Q_EMIT dataChanged(index(row), index(row));
            }
            continue;
        }
        int from = -1;
        for (int later = row + 1; later < m_rows.size(); ++later) {
            if (m_rows.at(later).id == entry.id) {
                from = later;
                break;
            }
        }
        if (from >= 0) {
            // Renamed: its place in the order changed
            beginMoveRows({}, from, from, {}, row);
            m_rows.move(from, row);
            endMoveRows();
            if (!(m_rows.at(row) == entry)) {
                m_rows[row] = entry;
                Q_EMIT dataChanged(index(row), index(row));
            }
        } else {
            beginInsertRows({}, row, row);
            m_rows.insert(row, entry);
            endInsertRows();
        }
    }

    if (m_rows.size() != before)
        Q_EMIT countChanged();
}

} // namespace MaiaAutostart
