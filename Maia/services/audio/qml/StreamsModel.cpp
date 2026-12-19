#include "StreamsModel.h"

namespace MaiaAudio {

StreamsModel::StreamsModel(QObject *parent)
    : SyncedListModel(parent)
{
    connect(AudioConnection::instance(), &AudioConnection::stateChanged, this, &StreamsModel::sync);
    sync();
}

void StreamsModel::sync()
{
    const int count = rowCount();
    syncRows(m_rows, AudioConnection::instance()->state().streams, [](const StreamInfo &s) { return s.id; });
    if (rowCount() != count)
        Q_EMIT countChanged();
}

int StreamsModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QVariant StreamsModel::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    const StreamInfo &s = m_rows.at(index.row());
    switch (role) {
    case IdRole: return s.id;
    case AppNameRole: return s.appName;
    case AppIdRole: return s.appId;
    case IconNameRole: return s.iconName;
    case BinaryRole: return s.binary;
    case TitleRole: return s.title;
    case DeviceRole: return s.device;
    case VolumeRole: return s.volume;
    case MutedRole: return s.muted;
    case PausedRole: return s.paused;
    }
    return {};
}

QHash<int, QByteArray> StreamsModel::roleNames() const
{
    return {
        {IdRole, "streamId"},
        {AppNameRole, "appName"},
        {AppIdRole, "appId"},
        {IconNameRole, "iconName"},
        {BinaryRole, "binary"},
        {TitleRole, "title"},
        {DeviceRole, "device"},
        {VolumeRole, "volume"},
        {MutedRole, "muted"},
        {PausedRole, "paused"},
    };
}

} // namespace MaiaAudio
