#pragma once

// DevicesModel: the outputs or the inputs (Audio.outputs, Audio.inputs), a list model of Maia.Audio.
// Data only: a shell or a page draws them (icons from `kind`, wording of its own).
//
// Devices with nothing plugged in (a monitor's sound with no monitor) are left out, as GNOME does,
// unless showUnavailable.

#include <QtQml/qqmlregistration.h>

#include "AudioConnection.h"
#include "RowSync.h"

namespace MaiaAudio {

class DevicesModel : public SyncedListModel
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Audio.outputs and Audio.inputs")

    Q_PROPERTY(int count READ rowCount NOTIFY countChanged)
    Q_PROPERTY(bool showUnavailable READ showUnavailable WRITE setShowUnavailable NOTIFY showUnavailableChanged)
    // The row of the default device (-1 none)
    Q_PROPERTY(int defaultRow READ defaultRow NOTIFY defaultRowChanged)
    // Grows with every change of a row: bindings that read get() use it as their dependency
    Q_PROPERTY(int revision READ revision NOTIFY revisionChanged)

public:
    enum Role {
        IdRole = Qt::UserRole + 1,
        NameRole,
        OriginRole,
        // Audio.DeviceKind
        KindRole,
        AvailableRole,
        VolumeRole,
        MutedRole,
        IsDefaultRole,
        CardRole,
        // A device of its card's current profile; false: a port of another profile (choosing it
        // with Audio.setDefault switches the card)
        ActiveRole,
        // The usable profiles its port is in (QStringList)
        ProfilesRole,
    };
    Q_ENUM(Role)

    enum class Direction { Outputs, Inputs };

    explicit DevicesModel(Direction direction, QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    bool showUnavailable() const { return m_showUnavailable; }
    void setShowUnavailable(bool show);
    int defaultRow() const;

    int revision() const { return m_revision; }

    // A device by its row (tests, delegates' helpers)
    Q_INVOKABLE QString idAt(int row) const;
    // A row as { deviceId, name, origin, kind, available, volume, muted, isDefault, card }, e.g.
    // for a list of choices
    Q_INVOKABLE QVariantMap get(int row) const;

Q_SIGNALS:
    void countChanged();
    void showUnavailableChanged();
    void defaultRowChanged();
    void revisionChanged();

private:
    void sync();

    const Direction m_direction;
    bool m_showUnavailable = false;
    QList<DeviceInfo> m_rows;
    int m_revision = 0;
};

} // namespace MaiaAudio
