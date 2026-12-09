#pragma once

// The connection of a program to the AppService of the apps service. One per process
// (instance()), shared by Apps and AppsModel.
//
// The applications come whole at the start of a connection and again after every change of the
// desktop entries (apps()), the user's favourites (desktop entry ids, in the user's order) likewise;
// both stay while the service is away. The lists of pinned applications (pins()) are watched once
// asked for, one subscription per list shared by everyone who shows it, and again after a new
// connection. A change of one is shown at once: the list changes here before the service answers,
// and an error puts back what the service says. Requests are answered in the GUI
// thread by a callback; a `context` object that is gone by then drops the answer.
//
// Socket: $MAIA_APPS_SOCKET, or $XDG_RUNTIME_DIR/maia/apps-$WAYLAND_DISPLAY.sock

#include "ServiceLink.h"

#include "apps.capnp.h"

#include <QList>
#include <QPointer>
#include <QStringList>
#include <QVariantMap>

#include <QHash>

#include <functional>
#include <map>
#include <mutex>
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

// The name of a list of pinned applications (Contract::PinList)
struct PinListName {
    enum class Scope { Global, Frontend };
    Scope scope = Scope::Frontend;
    QString frontend; // scope Frontend: "org.maia.lumen" (for now each frontend names itself: TODO.md 9)
    QString panel; // "taskbar", "dock", "startMenu"

    // This process's name of the list, one for each list: "global:<panel>",
    // "frontend:<frontend>/<panel>" (a frontend called "global" too)
    QString key() const;
};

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

    // The pinned applications of a list (ids in the user's order, installed or not), watched from
    // the first call on; `defaults` (groups of alternatives) start a list never saved. The key.
    QString watchPins(const PinListName &name, const QList<QStringList> &defaults);
    QStringList pins(const QString &key) const;
    // Before `before` ("": at the end); already pinned: moved there. Shown at once.
    void pin(const QString &key, const QString &app, const QString &before, QObject *context, Done done);
    void unpin(const QString &key, const QString &app, QObject *context, Done done);

Q_SIGNALS:
    void appsChanged();
    void favoritesChanged();
    // The pinned applications of a list changed (what pins(key) gives)
    void pinsChanged(const QString &key);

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
    std::map<QString, Contract::Subscription::Client> m_pinSubscriptions;

    // The lists watched in this process: GUI thread
    struct PinState {
        QStringList service; // what the service said (with the changes it confirmed)
        QStringList shown; // with the changes not answered yet
        int pending = 0;
    };
    QHash<QString, PinState> m_pins;
    friend class PinsListenerImpl;
    void setServicePins(const QString &key, const QStringList &list);
    void changePins(const QString &key, std::function<QStringList(const QStringList &)> change,
                    std::function<kj::Promise<QString>()> send, QObject *context, Done done);
    // What to watch, for the KJ thread (a new connection watches all again)
    struct PinWatch {
        PinListName name;
        QList<QStringList> defaults;
    };
    void watchPinsNow(const QString &key, const PinWatch &watch, kj::TaskSet &tasks);
    mutable std::mutex m_pinWatchesMutex;
    QHash<QString, PinWatch> m_pinWatches;
};

} // namespace MaiaApps
