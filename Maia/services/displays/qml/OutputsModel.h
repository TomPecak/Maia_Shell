#pragma once

// OutputsModel: the connected screens as the service reports them, left to right (a list model of
// Maia.Displays: Displays.outputs). Read only; DisplayLayout edits a layout.

#include <QAbstractListModel>
#include <QtQml/qqmlregistration.h>

namespace MaiaDisplays {

class OutputsModel : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Displays.outputs")

    Q_PROPERTY(int count READ rowCount NOTIFY countChanged)

public:
    enum Role {
        IdRole = Qt::UserRole + 1,
        NameRole,
        DescriptionRole,
        MakeRole,
        ModelRole,
        BuiltInRole,
        EnabledRole,
        PrimaryRole,
        XRole,
        YRole,
        WidthRole,
        HeightRole,
        RefreshRole,
        ScaleRole,
        TransformRole,
    };
    Q_ENUM(Role)

    explicit OutputsModel(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

Q_SIGNALS:
    void countChanged();
};

} // namespace MaiaDisplays
