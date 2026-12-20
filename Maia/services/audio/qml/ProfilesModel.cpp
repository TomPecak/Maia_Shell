#include "ProfilesModel.h"

#include <algorithm>

namespace MaiaAudio {

ProfilesModel::ProfilesModel(DevicesModel::Direction direction, QObject *parent)
    : SyncedListModel(parent)
    , m_direction(direction)
{
    connect(AudioConnection::instance(), &AudioConnection::stateChanged, this, &ProfilesModel::sync);
    sync();
}

void ProfilesModel::sync()
{
    const StateInfo &state = AudioConnection::instance()->state();
    const QList<DeviceInfo> &devices = m_direction == DevicesModel::Direction::Outputs ? state.outputs : state.inputs;
    const auto device = std::find_if(devices.cbegin(), devices.cend(), [](const DeviceInfo &d) { return d.isDefault; });
    const QString card = device != devices.cend() ? device->card : QString();

    // The card's profiles the device's port is in, in the card's order
    QList<Row> wanted;
    if (device != devices.cend()) {
        for (const CardInfo &c : state.cards) {
            if (c.name != card)
                continue;
            for (const ProfileInfo &p : c.profiles) {
                if (device->profiles.contains(p.name))
                    wanted.append({p.name, p.description, p.available, p.name == c.activeProfile});
            }
        }
    }

    const QString before = current();
    const int count = rowCount();
    if (wanted != m_rows)
        syncRows(m_rows, wanted, [](const Row &r) { return r.name; });
    if (card != m_card) {
        m_card = card;
        Q_EMIT cardChanged();
    }
    if (rowCount() != count)
        Q_EMIT countChanged();
    if (current() != before)
        Q_EMIT currentChanged();
}

QString ProfilesModel::current() const
{
    for (const Row &r : m_rows) {
        if (r.active)
            return r.name;
    }
    return {};
}

int ProfilesModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant ProfilesModel::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    const Row &r = m_rows.at(index.row());
    switch (role) {
    case NameRole: return r.name;
    case DescriptionRole: return r.description;
    case AvailableRole: return r.available;
    case ActiveRole: return r.active;
    }
    return {};
}

QHash<int, QByteArray> ProfilesModel::roleNames() const
{
    return {
        {NameRole, "name"},
        {DescriptionRole, "description"},
        {AvailableRole, "available"},
        {ActiveRole, "active"},
    };
}

} // namespace MaiaAudio
