#include "Apps.h"

#include "AppsConnection.h"

#include <QFutureWatcher>
#include <QGuiApplication>
#include <QJSEngine>
#include <QTimer>
#include <QWindow>

#include <KWaylandExtras>

#include <memory>

namespace MaiaApps {

namespace {

// How long the compositor may take for an activation token
constexpr int kTokenWait = 300;

} // namespace

Apps::Apps(QObject *parent)
    : QObject(parent)
{
    connect(AppsConnection::instance(), &ServiceLink::connectedChanged, this, &Apps::connectedChanged);
    connect(AppsConnection::instance(), &AppsConnection::appsChanged, this, [this] {
        ++m_revision;
        Q_EMIT appsChanged();
    });
}

Apps *Apps::create(QQmlEngine *, QJSEngine *)
{
    return new Apps;
}

bool Apps::connected() const
{
    return AppsConnection::instance()->isConnected();
}

std::function<void(const QString &)> Apps::reply(const QJSValue &callback)
{
    return [callback](const QString &error) {
        if (!callback.isCallable())
            return;
        QJSValue call = callback;
        const QJSValue result = call.call({error});
        if (result.isError())
            qWarning().noquote() << "[Maia.Apps] callback:" << result.toString();
    };
}

void Apps::appsFor(const QString &mimeType, const QJSValue &callback)
{
    AppsConnection::instance()->appsFor(mimeType, this, [this, callback](const QString &defaultApp, const QList<AppData> &apps) {
        QJSEngine *engine = qjsEngine(this);
        if (!engine || !callback.isCallable())
            return;
        QVariantList list;
        for (const AppData &app : apps)
            list.append(app.toMap());
        QJSValue call = callback;
        const QJSValue result = call.call({defaultApp, engine->toScriptValue(list)});
        if (result.isError())
            qWarning().noquote() << "[Maia.Apps] callback:" << result.toString();
    });
}

QVariantMap Apps::app(const QString &id) const
{
    const AppData *app = AppsConnection::instance()->find(id);
    return app ? app->toMap() : QVariantMap();
}

QString Apps::firstInstalled(const QStringList &ids) const
{
    for (const QString &id : ids) {
        if (AppsConnection::instance()->find(id))
            return id;
    }
    return {};
}

void Apps::setDefault(const QString &mimeType, const QString &appId, const QJSValue &callback)
{
    AppsConnection::instance()->setDefault(mimeType, appId, this, reply(callback));
}

void Apps::open(const QStringList &uris, QWindow *window, const QJSValue &callback)
{
    auto done = reply(callback);
    QPointer<Apps> self(this);
    withToken(window, {}, [self, uris, done](const QString &token) {
        if (self)
            AppsConnection::instance()->open(uris, token, self, done);
    });
}

void Apps::launch(const QString &appId, const QStringList &uris, QWindow *window, const QJSValue &callback)
{
    auto done = reply(callback);
    QPointer<Apps> self(this);
    QString appName = appId;
    if (appName.endsWith(QLatin1String(".desktop")))
        appName.chop(8);
    withToken(window, appName, [self, appId, uris, done](const QString &token) {
        if (self)
            AppsConnection::instance()->launch(appId, uris, token, self, done);
    });
}

void Apps::openTerminal(const QString &folder, QWindow *window, const QJSValue &callback)
{
    auto done = reply(callback);
    const QString terminal = AppsConnection::instance()->terminalApp();
    if (terminal.isEmpty()) {
        done(QStringLiteral("No terminal is installed"));
        return;
    }
    QPointer<Apps> self(this);
    QString appName = terminal;
    appName.chop(8);
    withToken(window, appName, [self, terminal, folder, done](const QString &token) {
        if (self)
            AppsConnection::instance()->launch(terminal, {}, token, self, done, folder);
    });
}

void Apps::withToken(QWindow *window, const QString &appId, std::function<void(const QString &)> send)
{
    if (!window || QGuiApplication::platformName() != QLatin1String("wayland")) {
        send(QString());
        return;
    }
    // Once: with the token, or without it when the compositor does not answer in time
    auto sent = std::make_shared<bool>(false);
    auto once = [sent, send](const QString &token) {
        if (*sent)
            return;
        *sent = true;
        send(token);
    };
    auto *watcher = new QFutureWatcher<QString>(this);
    connect(watcher, &QFutureWatcherBase::finished, this, [watcher, once] {
        once(watcher->result());
        watcher->deleteLater();
    });
    watcher->setFuture(KWaylandExtras::xdgActivationToken(window, appId));
    QTimer::singleShot(kTokenWait, this, [once] { once(QString()); });
}

} // namespace MaiaApps
