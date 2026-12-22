#include "FrontendsModel.h"

namespace MaiaFrontends {

FrontendsModel::FrontendsModel(QObject *parent)
    : SyncedListModel(parent)
{
    connect(FrontendsConnection::instance(), &FrontendsConnection::stateChanged, this, &FrontendsModel::sync);
    sync();
}

void FrontendsModel::sync()
{
    const StateData &state = FrontendsConnection::instance()->state();
    QList<Row> wanted;
    wanted.reserve(state.frontends.size());
    for (const FrontendData &frontend : state.frontends)
        wanted.append({frontend, frontend.id == state.active, frontend.id == state.pending});
    if (wanted == m_rows)
        return;
    const int count = rowCount();
    syncRows(m_rows, wanted, [](const Row &r) { return r.frontend.id; });
    if (rowCount() != count)
        Q_EMIT countChanged();
}

int FrontendsModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant FrontendsModel::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    const Row &row = m_rows.at(index.row());
    switch (role) {
    case IdRole: return row.frontend.id;
    case NameRole: return row.frontend.name;
    case DescriptionRole: return row.frontend.description;
    case IconRole: return row.frontend.icon;
    case PreviewRole: return row.frontend.preview;
    case FormFactorsRole: return row.frontend.formFactors;
    case VersionRole: return row.frontend.version;
    case DirectoryRole: return row.frontend.directory;
    case ActiveRole: return row.active;
    case PendingRole: return row.pending;
    }
    return {};
}

QHash<int, QByteArray> FrontendsModel::roleNames() const
{
    return {
        {IdRole, "frontendId"},
        {NameRole, "name"},
        {DescriptionRole, "description"},
        {IconRole, "icon"},
        {PreviewRole, "preview"},
        {FormFactorsRole, "formFactors"},
        {VersionRole, "version"},
        {DirectoryRole, "directory"},
        {ActiveRole, "active"},
        {PendingRole, "pending"},
    };
}

} // namespace MaiaFrontends
