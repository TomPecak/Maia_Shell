#pragma once

// The connection of a program to the AppService of the apps service. One per process
// (instance()), shared by Apps and AppsModel.
//
// The applications come whole at the start of a connection and again after every change of the
// desktop entries (apps()), the user's favourites (desktop entry ids, in the user's order) likewise;
// both stay while the service is away. Requests are answered in the GUI
// thread by a callback; a `context` object that is gone by then drops the answer.
//
// Socket: $MAIA_APPS_SOCKET, or $XDG_RUNTIME_DIR/maia/apps-$WAYLAND_DISPLAY.sock

#include "ServiceLink.h"

#include "apps.capnp.h"

#include <QList>
#include <QPointer>
#include <QStringList>
#include <QVariantMap>

#include <functional>
#include <memory>
#include <optional>

namespace MaiaApps {

class AppCatalog;

struct AppData {
    QString id;
    QString name;
    QString genericName;
    QString comment;
    QString icon;
    QStringList categories;
    QStringList keywords;
    QStringList mimeTypes;
    bool terminal = false;
    bool noDisplay = false;
    bool takesFiles = false;

    bool operator==(const AppData &) const = default;
    QVariantMap toMap() const;
};

} // namespace MaiaApps

// Only implicitly shared Qt values: moved in memory at once in a list
Q_DECLARE_TYPEINFO(MaiaApps::AppData, Q_RELOCATABLE_TYPE);

namespace MaiaApps {

class AppsConnection final : public ServiceLink
{
    Q_OBJECT

public:
    explicit AppsConnection(const QString &socketPath, QObject *parent = nullptr);
    ~AppsConnection() override;

    static AppsConnection *instance();
    static QString defaultSocketPath();

    // Sorted by name (AppCatalog: the order of the session's language)
    const QList<AppData> &apps() const;
    const AppData *find(const QString &id) const;
    // All of them as one snapshot, with their search keys; a new one after every change
    const std::shared_ptr<const AppCatalog> &catalog() const { return m_catalog; }
    // The user's favourites, ids of installed applications or not (FavoritesModel: the installed)
    const QStringList &favorites() const { return m_favorites; }

    // error "" when done; without a connection: an error at once
    using Done = std::function<void(const QString &error)>;
    void appsFor(const QString &mimeType, QObject *context, std::function<void(const QString &defaultApp, const QList<AppData> &apps)> done);
    void setDefault(const QString &mimeType, const QString &app, QObject *context, Done done);
    void launch(const QString &app, const QStringList &uris, const QString &activationToken, QObject *context, Done done,
                const QString &workingDirectory = {});
    // The installed terminals and the user's default (the service decides: kdeglobals, $TERMINAL…)
    void terminals(QObject *context, std::function<void(const QList<AppData> &terminals, const QString &defaultTerminal)> done);
    void setDefaultTerminal(const QString &app, QObject *context, Done done);
    // The default terminal in a folder
    void openTerminal(const QString &folder, const QString &activationToken, QObject *context, Done done);
    void open(const QStringList &uris, const QString &activationToken, QObject *context, Done done);
    // Before `before` ("": at the end); a favourite already: moved there
    void addFavorite(const QString &app, const QString &before, QObject *context, Done done);
    void removeFavorite(const QString &app, QObject *context, Done done);

Q_SIGNALS:
    void appsChanged();
    void favoritesChanged();

protected:
    void connected(capnp::Capability::Client bootstrap, kj::TaskSet &tasks) override;
    void disconnected() override;

private:
    friend class AppsListenerImpl;
    friend class FavoritesListenerImpl;
    void setCatalog(std::shared_ptr<const AppCatalog> catalog);
    void setFavorites(const QStringList &favorites);
    void request(QObject *context, Done done, std::function<kj::Promise<QString>()> send);

    std::shared_ptr<const AppCatalog> m_catalog;
    QStringList m_favorites;

    // KJ thread
    std::optional<Contract::AppService::Client> m_service;
    std::optional<Contract::Subscription::Client> m_subscription;
    std::optional<Contract::Subscription::Client> m_favoritesSubscription;
};

} // namespace MaiaApps
