#include "OutputsModel.h"

#include "DisplaysConnection.h"

namespace MaiaDisplays {

OutputsModel::OutputsModel(QObject *parent)
    : QAbstractListModel(parent)
{
    // The screens change seldom and come whole: the model starts over
    connect(DisplaysConnection::instance(), &DisplaysConnection::stateChanged, this, [this] {
        const int before = rowCount();
        beginResetModel();
        endResetModel();
        if (rowCount() != before)
            Q_EMIT countChanged();
    });
}

int OutputsModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(DisplaysConnection::instance()->state().outputs.size());
}

QVariant OutputsModel::data(const QModelIndex &index, int role) const
{
    const StateInfo &state = DisplaysConnection::instance()->state();
    if (!index.isValid() || index.row() >= state.outputs.size())
        return {};
    const OutputInfo &o = state.outputs.at(index.row());
    const ModeInfo mode = o.currentMode >= 0 && o.currentMode < o.modes.size() ? o.modes.at(o.currentMode) : ModeInfo{};
    switch (role) {
    case IdRole: return o.id;
    case Qt::DisplayRole:
    case NameRole: return o.name;
    case DescriptionRole: return o.description;
    case MakeRole: return o.make;
    case ModelRole: return o.model;
    case BuiltInRole: return o.builtIn;
    case EnabledRole: return o.enabled;
    case PrimaryRole: return o.id == state.primary;
    case XRole: return o.x;
    case YRole: return o.y;
    case WidthRole: return mode.width;
    case HeightRole: return mode.height;
    case RefreshRole: return mode.refresh;
    case ScaleRole: return o.scale;
    case TransformRole: return o.transform;
    }
    return {};
}

QHash<int, QByteArray> OutputsModel::roleNames() const
{
    return {
        {IdRole, "outputId"},
        {NameRole, "name"},
        {DescriptionRole, "description"},
        {MakeRole, "make"},
        {ModelRole, "modelName"},
        {BuiltInRole, "builtIn"},
        {EnabledRole, "enabled"},
        {PrimaryRole, "primary"},
        {XRole, "x"},
        {YRole, "y"},
        {WidthRole, "width"},
        {HeightRole, "height"},
        {RefreshRole, "refresh"},
        {ScaleRole, "scale"},
        {TransformRole, "transform"},
    };
}

} // namespace MaiaDisplays
