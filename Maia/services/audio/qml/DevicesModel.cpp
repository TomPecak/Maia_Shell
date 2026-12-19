#include "DevicesModel.h"

namespace MaiaAudio {

DevicesModel::DevicesModel(Direction direction, QObject *parent)
    : SyncedListModel(parent)
    , m_direction(direction)
{
    connect(AudioConnection::instance(), &AudioConnection::stateChanged, this, &DevicesModel::sync);
    sync();
}

void DevicesModel::sync()
{
    const StateInfo &state = AudioConnection::instance()->state();
    const QList<DeviceInfo> &all = m_direction == Direction::Outputs ? state.outputs : state.inputs;
    QList<DeviceInfo> wanted;
    for (const DeviceInfo &d : all) {
        if (d.available || m_showUnavailable)
            wanted.append(d);
    }
    const int count = rowCount();
    const int before = defaultRow();
    syncRows(m_rows, wanted, [](const DeviceInfo &d) { return d.id; });
    if (rowCount() != count)
        Q_EMIT countChanged();
    if (defaultRow() != before)
        Q_EMIT defaultRowChanged();
}

int DevicesModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant DevicesModel::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    const DeviceInfo &d = m_rows.at(index.row());
    switch (role) {
    case IdRole: return d.id;
    case NameRole: return d.name;
    case OriginRole: return d.origin;
    case KindRole: return d.kind;
    case AvailableRole: return d.available;
    case VolumeRole: return d.volume;
    case MutedRole: return d.muted;
    case IsDefaultRole: return d.isDefault;
    case CardRole: return d.card;
    }
    return {};
}

QHash<int, QByteArray> DevicesModel::roleNames() const
{
    return {
        {IdRole, "deviceId"},
        {NameRole, "name"},
        {OriginRole, "origin"},
        {KindRole, "kind"},
        {AvailableRole, "available"},
        {VolumeRole, "volume"},
        {MutedRole, "muted"},
        {IsDefaultRole, "isDefault"},
        {CardRole, "card"},
    };
}

void DevicesModel::setShowUnavailable(bool show)
{
    if (m_showUnavailable == show)
        return;
    m_showUnavailable = show;
    sync();
    Q_EMIT showUnavailableChanged();
}

int DevicesModel::defaultRow() const
{
    for (int row = 0; row < m_rows.size(); ++row) {
        if (m_rows.at(row).isDefault)
            return row;
    }
    return -1;
}

QString DevicesModel::idAt(int row) const
{
    return row >= 0 && row < m_rows.size() ? m_rows.at(row).id : QString();
}

} // namespace MaiaAudio
