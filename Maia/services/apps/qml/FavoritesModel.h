#pragma once

// FavoritesModel: the user's favourite applications, in the user's order. One list for every shell,
// kept by the apps service (watchFavorites); the installed ones are the rows, with the roles of
// AppsModel (its filter applies too, keeping the order). Not what a shell pins to its own taskbar
// or dock: that is the shell's layout.
//
//   FavoritesModel { id: favorites }
//   favorites.add(appId)                 // at the end; add(appId, before): before another one
//   favorites.remove(appId)
//   favorites.ids.includes(appId)        // a favourite? (bindings follow it)

#include "AppsModel.h"

#include <QJSValue>

namespace MaiaApps {

class FavoritesModel : public AppsModel
{
    Q_OBJECT
    QML_ELEMENT

    // Every favourite's id, installed or not, in order
    Q_PROPERTY(QStringList ids READ ids NOTIFY idsChanged)

public:
    explicit FavoritesModel(QObject *parent = nullptr);

    QStringList ids() const;

    // Before the favourite `before` ("": at the end); already one: moved there. callback(error):
    // "" when done (the rows follow when the service tells the new list)
    Q_INVOKABLE void add(const QString &appId, const QString &before = {}, const QJSValue &callback = {});
    Q_INVOKABLE void remove(const QString &appId, const QJSValue &callback = {});

Q_SIGNALS:
    void idsChanged();

protected:
    QList<int> rows(const AppCatalog &catalog) const override;

private:
    std::function<void(const QString &)> reply(const QJSValue &callback, const char *what, const QString &appId);
};

} // namespace MaiaApps
