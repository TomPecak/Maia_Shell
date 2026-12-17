#include "ScreensModel.h"

#include <QGuiApplication>

namespace MaiaDisplays {

ScreensModel::ScreensModel(QObject *parent)
    : QAbstractListModel(parent)
{
    connect(qGuiApp, &QGuiApplication::screenAdded, this, &ScreensModel::sync);
    // Emitted while the screen still exists: dropped from the rows by its pointer
    connect(qGuiApp, &QGuiApplication::screenRemoved, this, [this](QScreen *screen) {
        const int row = m_screens.indexOf(screen);
        if (row < 0)
            return;
        beginRemoveRows({}, row, row);
        m_screens.removeAt(row);
        endRemoveRows();
        Q_EMIT countChanged();
    });
    sync();
}

int ScreensModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_screens.size());
}

QVariant ScreensModel::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    QScreen *screen = m_screens.at(index.row());
    switch (role) {
    case ScreenRole:
        return QVariant::fromValue(screen);
    case NameRole:
        return screen->name();
    }
    return {};
}

QHash<int, QByteArray> ScreensModel::roleNames() const
{
    return {{ScreenRole, "screen"}, {NameRole, "name"}};
}

void ScreensModel::setExcept(QScreen *screen)
{
    if (m_except == screen)
        return;
    m_except = screen;
    sync();
    Q_EMIT exceptChanged();
}

void ScreensModel::sync()
{
    QList<QScreen *> wanted = QGuiApplication::screens();
    wanted.removeAll(m_except.data());
    const int before = int(m_screens.size());
    // Rows that are not wanted any more, from the end
    for (int row = int(m_screens.size()) - 1; row >= 0; --row) {
        if (!wanted.contains(m_screens.at(row))) {
            beginRemoveRows({}, row, row);
            m_screens.removeAt(row);
            endRemoveRows();
        }
    }
    // The missing ones, in Qt's order
    for (int row = 0; row < wanted.size(); ++row) {
        if (row < m_screens.size() && m_screens.at(row) == wanted.at(row))
            continue;
        const int at = int(m_screens.indexOf(wanted.at(row)));
        if (at >= 0) {
            beginMoveRows({}, at, at, {}, row);
            m_screens.move(at, row);
            endMoveRows();
        } else {
            beginInsertRows({}, row, row);
            m_screens.insert(row, wanted.at(row));
            endInsertRows();
        }
    }
    if (m_screens.size() != before)
        Q_EMIT countChanged();
}

} // namespace MaiaDisplays
