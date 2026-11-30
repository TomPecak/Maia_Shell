#include "FavoritesModel.h"

#include "AppCatalog.h"

#include <QDebug>

namespace MaiaApps {

FavoritesModel::FavoritesModel(QObject *parent)
    : AppsModel(parent)
{
    connect(AppsConnection::instance(), &AppsConnection::favoritesChanged, this, [this] {
        rebuild();
        Q_EMIT idsChanged();
    });
    // The base class built its rows as all applications
    rebuild();
}

QStringList FavoritesModel::ids() const
{
    return AppsConnection::instance()->favorites();
}

QList<int> FavoritesModel::rows(const AppCatalog &catalog) const
{
    const AppCatalog::Query query = AppCatalog::query(filter());
    if (query.isEmpty() && onlyMatches())
        return {};
    QList<int> out;
    for (const QString &id : AppsConnection::instance()->favorites()) {
        const int index = catalog.indexOf(id);
        // Not installed (any more): no row, it stays a favourite
        if (index >= 0 && catalog.rank(index, query) >= 0 && !out.contains(index))
            out.append(index);
    }
    return out;
}

std::function<void(const QString &)> FavoritesModel::reply(const QJSValue &callback, const char *what, const QString &appId)
{
    return [callback, what, appId](const QString &error) {
        if (!error.isEmpty())
            qWarning().noquote() << "[Maia.Apps]" << what << appId << ":" << error;
        if (!callback.isCallable())
            return;
        QJSValue call = callback;
        const QJSValue result = call.call({error});
        if (result.isError())
            qWarning().noquote() << "[Maia.Apps] callback:" << result.toString();
    };
}

void FavoritesModel::add(const QString &appId, const QString &before, const QJSValue &callback)
{
    AppsConnection::instance()->addFavorite(appId, before, this, reply(callback, "favourite not added:", appId));
}

void FavoritesModel::remove(const QString &appId, const QJSValue &callback)
{
    AppsConnection::instance()->removeFavorite(appId, this, reply(callback, "favourite not removed:", appId));
}

} // namespace MaiaApps
