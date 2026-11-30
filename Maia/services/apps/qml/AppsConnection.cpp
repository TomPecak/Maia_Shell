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

// --- KJ thread ---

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
}

void AppsConnection::disconnected()
{
    m_favoritesSubscription.reset();
    m_subscription.reset();
    m_service.reset();
}

} // namespace MaiaApps
