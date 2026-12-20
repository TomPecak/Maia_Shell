#pragma once

// ProfilesModel: the profiles of the default output's or input's card that its port is in
// (Audio.outputProfiles, Audio.inputProfiles), a list model of Maia.Audio: what GNOME offers as a
// device's "Configuration". Never "off" nor "pro-audio" (the service leaves them out); one row, or
// none, means there is nothing to choose. Data only: a page draws it and shows it when count > 1.
//
//   ComboField { model: Audio.outputProfiles; textRole: "description"; valueRole: "name"
//                value: Audio.outputProfiles.current; onActivated: Audio.setOutputProfile(currentValue) }
//
// Rows change only when the profiles do (not with a volume), a row at a time.

#include <QtQml/qqmlregistration.h>

#include "AudioConnection.h"
#include "DevicesModel.h"
#include "RowSync.h"

namespace MaiaAudio {

class ProfilesModel : public SyncedListModel
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Audio.outputProfiles and Audio.inputProfiles")

    Q_PROPERTY(int count READ rowCount NOTIFY countChanged)
    // The device's card ("" no default device)
    Q_PROPERTY(QString card READ card NOTIFY cardChanged)
    // The card's active profile when it is one of the rows, else ""
    Q_PROPERTY(QString current READ current NOTIFY currentChanged)

public:
    enum Role {
        NameRole = Qt::UserRole + 1,
        // "Play HiFi quality Music (HDMI1, HDMI2, HDMI3, Mic1, Mic2, Speaker)"
        DescriptionRole,
        AvailableRole,
        ActiveRole,
    };
    Q_ENUM(Role)

    explicit ProfilesModel(DevicesModel::Direction direction, QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    QString card() const { return m_card; }
    QString current() const;

Q_SIGNALS:
    void countChanged();
    void cardChanged();
    void currentChanged();

private:
    struct Row {
        QString name;
        QString description;
        bool available = true;
        bool active = false;
        bool operator==(const Row &) const = default;
    };

    void sync();

    const DevicesModel::Direction m_direction;
    QString m_card;
    QList<Row> m_rows;
};

} // namespace MaiaAudio
