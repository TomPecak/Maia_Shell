#include "AppsConnection.h"

#include "AppCatalog.h"

#include <QCoreApplication>
#include <QTimer>

namespace MaiaApps {

namespace C = Contract;

namespace {

AppsConnection *s_instance = nullptr;

QString toQString(capnp::Text::Reader text)
{
    return QString::fromUtf8(text.cStr(), int(text.size()));
}

QStringList toList(capnp::List<capnp::Text>::Reader list)
{
    QStringList out;
    out.reserve(list.size());
    for (auto t : list)
        out.append(toQString(t));
    return out;
}

AppData readApp(C::App::Reader a)
{
    AppData app;
    app.id = toQString(a.getId());
    app.name = toQString(a.getName());
    app.genericName = toQString(a.getGenericName());
    app.comment = toQString(a.getComment());
    app.icon = toQString(a.getIcon());
    app.categories = toList(a.getCategories());
    app.keywords = toList(a.getKeywords());
    app.mimeTypes = toList(a.getMimeTypes());
    app.terminal = a.getTerminal();
    app.noDisplay = a.getNoDisplay();
    app.takesFiles = a.getTakesFiles();
    return app;
}

QList<AppData> readApps(capnp::List<C::App>::Reader list)
{
    QList<AppData> apps;
    apps.reserve(list.size());
    for (auto a : list)
        apps.append(readApp(a));
    return apps;
}

QString errorOf(C::Result::Reader result)
{
    if (result.getOk())
        return {};
    const QString message = toQString(result.getMessage());
    return message.isEmpty() ? QStringLiteral("It did not work") : message;
}

void setTexts(capnp::List<capnp::Text>::Builder list, const QStringList &texts)
{
    for (int i = 0; i < texts.size(); ++i)
        list.set(i, texts.at(i).toUtf8().constData());
}

} // namespace

QVariantMap AppData::toMap() const
{
    return {
        {QStringLiteral("id"), id},
        {QStringLiteral("name"), name},
        {QStringLiteral("genericName"), genericName},
        {QStringLiteral("comment"), comment},
        {QStringLiteral("icon"), icon},
        {QStringLiteral("categories"), categories},
        {QStringLiteral("keywords"), keywords},
        {QStringLiteral("mimeTypes"), mimeTypes},
        {QStringLiteral("terminal"), terminal},
        {QStringLiteral("noDisplay"), noDisplay},
        {QStringLiteral("takesFiles"), takesFiles},
    };
}

class AppsListenerImpl final : public C::AppsListener::Server
{
public:
    explicit AppsListenerImpl(AppsConnection *connection)
        : m_connection(connection)
    {
    }

protected:
    kj::Promise<void> apps(AppsContext context) override
    {
        // Sorted and prepared for searching here, not in the GUI thread
        auto catalog = AppCatalog::build(readApps(context.getParams().getApps()));
        m_connection->toGui([c = m_connection, catalog = std::move(catalog)] { c->setCatalog(catalog); });
        return kj::READY_NOW;
    }

private:
    AppsConnection *m_connection;
};

class FavoritesListenerImpl final : public C::FavoritesListener::Server
{
public:
    explicit FavoritesListenerImpl(AppsConnection *connection)
        : m_connection(connection)
    {
    }

protected:
    kj::Promise<void> favorites(FavoritesContext context) override
    {
        QStringList list = toList(context.getParams().getApps());
        m_connection->toGui([c = m_connection, list = std::move(list)] { c->setFavorites(list); });
        return kj::READY_NOW;
    }

private:
    AppsConnection *m_connection;
};

class PinsListenerImpl final : public C::PinsListener::Server
{
public:
    PinsListenerImpl(AppsConnection *connection, QString key)
        : m_connection(connection)
        , m_key(std::move(key))
    {
    }

protected:
    kj::Promise<void> pins(PinsContext context) override
    {
        QStringList list = toList(context.getParams().getApps());
        m_connection->toGui([c = m_connection, key = m_key, list = std::move(list)] { c->setServicePins(key, list); });
        return kj::READY_NOW;
    }

private:
    AppsConnection *m_connection;
    QString m_key;
};

namespace {

// The service's rule (pins.rs, favorites.rs): `app` before `before`, else at the end; once
QStringList insertedPin(const QStringList &list, const QString &app, const QString &before)
{
    QStringList out = list;
    out.removeAll(app);
    const qsizetype at = before.isEmpty() ? -1 : out.indexOf(before);
    out.insert(at < 0 ? out.size() : at, app);
    return out;
}

QStringList removedPin(const QStringList &list, const QString &app)
{
    QStringList out = list;
    out.removeAll(app);
    return out;
}

} // namespace

QString PinListName::key() const
{
    if (scope == Scope::Global)
        return QStringLiteral("global:") + panel;
    return QStringLiteral("frontend:") + frontend + QLatin1Char('/') + panel;
}

AppsConnection::AppsConnection(const QString &socketPath, QObject *parent)
    : ServiceLink(socketPath, QStringLiteral("Maia.Apps"), parent)
    , m_catalog(AppCatalog::empty())
{
    start();
}

AppsConnection::~AppsConnection()
{
    stop();
    if (s_instance == this)
        s_instance = nullptr;
}

AppsConnection *AppsConnection::instance()
{
    if (!s_instance) {
        // Lives as long as the application; its thread ends before the application object is gone
        s_instance = new AppsConnection(defaultSocketPath(), QCoreApplication::instance());
    }
    return s_instance;
}

QString AppsConnection::defaultSocketPath()
{
    return socketPathFor("MAIA_APPS_SOCKET", QStringLiteral("apps"));
}

const QList<AppData> &AppsConnection::apps() const
{
    return m_catalog->apps();
}

const AppData *AppsConnection::find(const QString &id) const
{
    return m_catalog->find(id);
}

void AppsConnection::setCatalog(std::shared_ptr<const AppCatalog> catalog)
{
    if (catalog->apps() == m_catalog->apps())
        return;
    m_catalog = std::move(catalog);
    Q_EMIT appsChanged();
}

void AppsConnection::setFavorites(const QStringList &favorites)
{
    if (favorites == m_favorites)
        return;
    m_favorites = favorites;
    Q_EMIT favoritesChanged();
}

// --- Requests ---

void AppsConnection::request(QObject *context, Done done, std::function<kj::Promise<QString>()> send)
{
    if (!isConnected()) {
        QTimer::singleShot(0, context, [done] { done(QStringLiteral("The apps service is not running")); });
        return;
    }
    post([this, ctx = QPointer<QObject>(context), done = std::move(done), send = std::move(send)](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        tasks.add(send().then(
            [this, ctx, done](QString error) {
                toGui([ctx, done, error] {
                    if (ctx)
                        done(error);
                });
            },
            [this, ctx, done](kj::Exception &&e) {
                const QString error = QString::fromUtf8(e.getDescription().cStr());
                toGui([ctx, done, error] {
                    if (ctx)
                        done(error);
                });
            }));
    });
}

void AppsConnection::appsFor(const QString &mimeType, QObject *context,
                             std::function<void(const QString &, const QList<AppData> &)> done)
{
    post([this, mimeType, ctx = QPointer<QObject>(context), done = std::move(done)](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        auto request = m_service->appsForRequest();
        request.setMimeType(mimeType.toUtf8().constData());
        tasks.add(request.send().then([this, ctx, done](auto response) {
            const QString defaultApp = toQString(response.getDefaultApp());
            QList<AppData> apps = readApps(response.getApps());
            toGui([ctx, done, defaultApp, apps = std::move(apps)] {
                if (ctx)
                    done(defaultApp, apps);
            });
        }));
    });
}

void AppsConnection::setDefault(const QString &mimeType, const QString &app, QObject *context, Done done)
{
    request(context, std::move(done), [this, mimeType, app] {
        auto request = m_service->setDefaultRequest();
        request.setMimeType(mimeType.toUtf8().constData());
        request.setApp(app.toUtf8().constData());
        return request.send().then([](auto response) { return errorOf(response.getResult()); });
    });
}

void AppsConnection::terminals(QObject *context, std::function<void(const QList<AppData> &, const QString &)> done)
{
    post([this, ctx = QPointer<QObject>(context), done = std::move(done)](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        tasks.add(m_service->terminalsRequest().send().then([this, ctx, done](auto response) {
            QList<AppData> list = readApps(response.getTerminals());
            const QString defaultTerminal = toQString(response.getDefaultTerminal());
            toGui([ctx, done, list = std::move(list), defaultTerminal] {
                if (ctx)
                    done(list, defaultTerminal);
            });
        }));
    });
}

void AppsConnection::setDefaultTerminal(const QString &app, QObject *context, Done done)
{
    request(context, std::move(done), [this, app] {
        auto request = m_service->setDefaultTerminalRequest();
        request.setApp(app.toUtf8().constData());
        return request.send().then([](auto response) { return errorOf(response.getResult()); });
    });
}

void AppsConnection::openTerminal(const QString &folder, const QString &activationToken, QObject *context, Done done)
{
    request(context, std::move(done), [this, folder, activationToken] {
        auto request = m_service->openTerminalRequest();
        request.setFolder(folder.toUtf8().constData());
        request.setActivationToken(activationToken.toUtf8().constData());
        return request.send().then([](auto response) { return errorOf(response.getResult()); });
    });
}

void AppsConnection::launch(const QString &app, const QStringList &uris, const QString &activationToken, QObject *context, Done done,
                            const QString &workingDirectory)
{
    request(context, std::move(done), [this, app, uris, activationToken, workingDirectory] {
        auto request = m_service->launchRequest();
        request.setApp(app.toUtf8().constData());
        setTexts(request.initUris(uris.size()), uris);
        request.setActivationToken(activationToken.toUtf8().constData());
        request.setWorkingDirectory(workingDirectory.toUtf8().constData());
        return request.send().then([](auto response) { return errorOf(response.getResult()); });
    });
}

void AppsConnection::open(const QStringList &uris, const QString &activationToken, QObject *context, Done done)
{
    request(context, std::move(done), [this, uris, activationToken] {
        auto request = m_service->openRequest();
        setTexts(request.initUris(uris.size()), uris);
        request.setActivationToken(activationToken.toUtf8().constData());
        return request.send().then([](auto response) { return errorOf(response.getResult()); });
    });
}

void AppsConnection::addFavorite(const QString &app, const QString &before, QObject *context, Done done)
{
    request(context, std::move(done), [this, app, before] {
        auto request = m_service->addFavoriteRequest();
        request.setApp(app.toUtf8().constData());
        request.setBefore(before.toUtf8().constData());
        return request.send().then([](auto response) { return errorOf(response.getResult()); });
    });
}

void AppsConnection::removeFavorite(const QString &app, QObject *context, Done done)
{
    request(context, std::move(done), [this, app] {
        auto request = m_service->removeFavoriteRequest();
        request.setApp(app.toUtf8().constData());
        return request.send().then([](auto response) { return errorOf(response.getResult()); });
    });
}

// --- Pinned applications ---

QString AppsConnection::watchPins(const PinListName &name, const QList<QStringList> &defaults)
{
    const QString key = name.key();
    if (m_pins.contains(key))
        return key;
    m_pins.insert(key, PinState{});
    const PinWatch watch{name, defaults};
    {
        std::lock_guard lock(m_pinWatchesMutex);
        m_pinWatches.insert(key, watch);
    }
    // Without a connection the post is dropped: connected() watches every list then
    post([this, key, watch](kj::TaskSet &tasks) { watchPinsNow(key, watch, tasks); });
    return key;
}

QStringList AppsConnection::pins(const QString &key) const
{
    return m_pins.value(key).shown;
}

void AppsConnection::setServicePins(const QString &key, const QStringList &list)
{
    auto state = m_pins.find(key);
    if (state == m_pins.end())
        return;
    state->service = list;
    // Changes not answered yet stay shown; the last answer shows what the service has then
    if (state->pending > 0 || state->shown == list)
        return;
    state->shown = list;
    Q_EMIT pinsChanged(key);
}

void AppsConnection::changePins(const QString &key, std::function<QStringList(const QStringList &)> change,
                                std::function<kj::Promise<QString>()> send, QObject *context, Done done)
{
    auto state = m_pins.find(key);
    if (state == m_pins.end()) {
        QTimer::singleShot(0, context, [done] { done(QStringLiteral("The list is not watched")); });
        return;
    }
    if (isConnected()) {
        ++state->pending;
        const QStringList shown = change(state->shown);
        if (shown != state->shown) {
            state->shown = shown;
            Q_EMIT pinsChanged(key);
        }
    }
    request(this, [this, key, change, ctx = QPointer<QObject>(context), done = std::move(done)](const QString &error) {
        auto state = m_pins.find(key);
        if (state != m_pins.end()) {
            // Done: so until the service's new list, which may come after this answer
            if (error.isEmpty())
                state->service = change(state->service);
            if (state->pending > 0)
                --state->pending;
            if (state->pending == 0 && state->shown != state->service) {
                state->shown = state->service;
                Q_EMIT pinsChanged(key);
            }
        }
        if (ctx)
            done(error);
    }, std::move(send));
}

namespace {

void setPinList(C::PinList::Builder list, const PinListName &name)
{
    list.setScope(name.scope == PinListName::Scope::Global ? C::PinScope::GLOBAL : C::PinScope::FRONTEND);
    list.setFrontend(name.frontend.toUtf8().constData());
    list.setPanel(name.panel.toUtf8().constData());
}

} // namespace

void AppsConnection::pin(const QString &key, const QString &app, const QString &before, QObject *context, Done done)
{
    PinListName name;
    {
        std::lock_guard lock(m_pinWatchesMutex);
        name = m_pinWatches.value(key).name;
    }
    changePins(key, [app, before](const QStringList &list) { return insertedPin(list, app, before); },
               [this, name, app, before] {
                   auto request = m_service->pinRequest();
                   setPinList(request.initList(), name);
                   request.setApp(app.toUtf8().constData());
                   request.setBefore(before.toUtf8().constData());
                   return request.send().then([](auto response) { return errorOf(response.getResult()); });
               },
               context, std::move(done));
}

void AppsConnection::unpin(const QString &key, const QString &app, QObject *context, Done done)
{
    PinListName name;
    {
        std::lock_guard lock(m_pinWatchesMutex);
        name = m_pinWatches.value(key).name;
    }
    changePins(key, [app](const QStringList &list) { return removedPin(list, app); },
               [this, name, app] {
                   auto request = m_service->unpinRequest();
                   setPinList(request.initList(), name);
                   request.setApp(app.toUtf8().constData());
                   return request.send().then([](auto response) { return errorOf(response.getResult()); });
               },
               context, std::move(done));
}

// --- KJ thread ---

void AppsConnection::watchPinsNow(const QString &key, const PinWatch &watch, kj::TaskSet &tasks)
{
    if (!m_service || m_pinSubscriptions.count(key) > 0)
        return;
    auto request = m_service->watchPinsRequest();
    setPinList(request.initList(), watch.name);
    auto defaults = request.initDefaults(watch.defaults.size());
    for (int i = 0; i < watch.defaults.size(); ++i)
        setTexts(defaults.init(i, watch.defaults.at(i).size()), watch.defaults.at(i));
    request.setListener(kj::heap<PinsListenerImpl>(this, key));
    auto watched = request.send();
    // Kept for the whole connection: releasing it would stop the listener
    m_pinSubscriptions.emplace(key, watched.getSubscription());
    tasks.add(watched.ignoreResult());
}

void AppsConnection::connected(capnp::Capability::Client bootstrap, kj::TaskSet &tasks)
{
    m_service = bootstrap.castAs<C::AppService>();
    auto watch = m_service->watchAppsRequest();
    watch.setListener(kj::heap<AppsListenerImpl>(this));
    auto watched = watch.send();
    // Kept for the whole connection: releasing it would stop the listener
    m_subscription = watched.getSubscription();
    tasks.add(watched.ignoreResult());

    auto watchFavorites = m_service->watchFavoritesRequest();
    watchFavorites.setListener(kj::heap<FavoritesListenerImpl>(this));
    auto favorites = watchFavorites.send();
    m_favoritesSubscription = favorites.getSubscription();
    tasks.add(favorites.ignoreResult());

    // Every list watched in this process, again
    QHash<QString, PinWatch> watches;
    {
        std::lock_guard lock(m_pinWatchesMutex);
        watches = m_pinWatches;
    }
    for (auto it = watches.cbegin(); it != watches.cend(); ++it)
        watchPinsNow(it.key(), it.value(), tasks);
}

void AppsConnection::disconnected()
{
    m_favoritesSubscription.reset();
    m_pinSubscriptions.clear();
    m_subscription.reset();
    m_service.reset();
}

} // namespace MaiaApps
