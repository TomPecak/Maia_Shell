#pragma once

// FrontendsModel: the frontends installed, by name (Frontends.installed), for a menu or a settings
// page. Data only: its icon, preview and words are for the page to draw. A change (a switch: the
// active one) changes only the rows that change, never a reset, so a view keeps its delegates.

#include "FrontendsConnection.h"
#include "RowSync.h"

#include <QtQml/qqmlregistration.h>

namespace MaiaFrontends {

class FrontendsModel : public SyncedListModel
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Frontends.installed")

    Q_PROPERTY(int count READ rowCount NOTIFY countChanged)

public:
    enum Role {
        IdRole = Qt::UserRole + 1, // "org.maia.lumen"
        NameRole,
        DescriptionRole,
        IconRole, // an icon name, or an absolute path
        PreviewRole, // an absolute path ("" none)
        FormFactorsRole, // QStringList: "desktop", "tablet", "handset", "tv", "watch"
        VersionRole,
        DirectoryRole,
        ActiveRole, // its shell runs
        PendingRole, // a switch to it is under way
    };
    Q_ENUM(Role)

    explicit FrontendsModel(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

Q_SIGNALS:
    void countChanged();

private:
    struct Row {
        FrontendData frontend;
        bool active = false;
        bool pending = false;
        bool operator==(const Row &) const = default;
    };

    void sync();

    QList<Row> m_rows;
};

} // namespace MaiaFrontends
