#pragma once

// Brings a list model's rows to a new list a row at a time (by each row's key): rows that went are
// removed, new ones inserted, moved ones moved and changed ones told (dataChanged), never a reset,
// so a view keeps its delegates and their state (a slider being dragged, a list's scroll).

#include <QAbstractListModel>
#include <QList>

namespace MaiaFrontends {

// A model whose rows can be synced: it calls these from inside the class (they are protected)
class SyncedListModel : public QAbstractListModel
{
public:
    using QAbstractListModel::QAbstractListModel;

protected:
    template<typename T, typename Key>
    void syncRows(QList<T> &rows, const QList<T> &wanted, Key key)
    {
        const auto indexOf = [&](const QList<T> &list, const auto &k, qsizetype from) -> qsizetype {
            for (qsizetype i = from; i < list.size(); ++i) {
                if (key(list.at(i)) == k)
                    return i;
            }
            return -1;
        };
        for (qsizetype row = rows.size() - 1; row >= 0; --row) {
            if (indexOf(wanted, key(rows.at(row)), 0) < 0) {
                beginRemoveRows({}, int(row), int(row));
                rows.removeAt(row);
                endRemoveRows();
            }
        }
        for (qsizetype row = 0; row < wanted.size(); ++row) {
            const T &item = wanted.at(row);
            const qsizetype at = indexOf(rows, key(item), row);
            if (at < 0) {
                beginInsertRows({}, int(row), int(row));
                rows.insert(row, item);
                endInsertRows();
                continue;
            }
            if (at != row) {
                beginMoveRows({}, int(at), int(at), {}, int(row));
                rows.move(at, row);
                endMoveRows();
            }
            if (!(rows.at(row) == item)) {
                rows[row] = item;
                Q_EMIT dataChanged(index(int(row)), index(int(row)));
            }
        }
    }
};

} // namespace MaiaFrontends
