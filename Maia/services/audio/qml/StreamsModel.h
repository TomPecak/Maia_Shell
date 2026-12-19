#pragma once

// StreamsModel: the applications that play (Audio.streams), a list model of Maia.Audio, for the
// volume of each (as GNOME's Volume Levels). Data only: the icon through Maia.Apps (appId, binary)
// or iconName, the wording the page's.

#include <QtQml/qqmlregistration.h>

#include "AudioConnection.h"
#include "RowSync.h"

namespace MaiaAudio {

class StreamsModel : public SyncedListModel
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Audio.streams")

    Q_PROPERTY(int count READ rowCount NOTIFY countChanged)

public:
    enum Role {
        IdRole = Qt::UserRole + 1,
        AppNameRole,
        AppIdRole,
        IconNameRole,
        BinaryRole,
        TitleRole,
        // The output it plays on (a device's id)
        DeviceRole,
        VolumeRole,
        MutedRole,
        PausedRole,
    };
    Q_ENUM(Role)

    explicit StreamsModel(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

Q_SIGNALS:
    void countChanged();

private:
    void sync();

    QList<StreamInfo> m_rows;
};

} // namespace MaiaAudio
