#include "Apps.h"

#include "AppsConnection.h"

#include <JsFunction.h>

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
        // A terminal installed or removed
        refreshTerminals();
    });
    connect(AppsConnection::instance(), &ServiceLink::connectedChanged, this, &Apps::refreshTerminals);
    refreshTerminals();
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
    // Through the connection's thread: the JS function only as a JsFunction
    return [callback = JsFunction(callback)](const QString &error) {
        if (!callback.isCallable())
            return;
        const QJSValue result = callback.call({error});
        if (result.isError())
            qWarning().noquote() << "[Maia.Apps] callback:" << result.toString();
    };
}

void Apps::appsFor(const QString &mimeType, const QJSValue &callback)
{
    AppsConnection::instance()->appsFor(mimeType, this, [this, callback = JsFunction(callback)](const QString &defaultApp, const QList<AppData> &apps) {
        QJSEngine *engine = qjsEngine(this);
        if (!engine || !callback.isCallable())
            return;
        QVariantList list;
        for (const AppData &app : apps)
            list.append(app.toMap());
        const QJSValue result = callback.call({defaultApp, engine->toScriptValue(list)});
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

void Apps::refreshTerminals()
{
    AppsConnection::instance()->terminals(this, [this](const QList<AppData> &terminals, const QString &defaultTerminal) {
        QVariantList list;
        for (const AppData &app : terminals)
            list.append(app.toMap());
        if (list == m_terminals && defaultTerminal == m_defaultTerminal)
            return;
        m_terminals = list;
        m_defaultTerminal = defaultTerminal;
        Q_EMIT terminalsChanged();
    });
}

void Apps::openTerminal(const QString &folder, QWindow *window, const QJSValue &callback)
{
    auto done = reply(callback);
    QPointer<Apps> self(this);
    // The token for the terminal the service will choose
    QString appName = m_defaultTerminal;
    if (appName.endsWith(QLatin1String(".desktop")))
        appName.chop(8);
    withToken(window, appName, [self, folder, done](const QString &token) {
        if (self)
            AppsConnection::instance()->openTerminal(folder, token, self, done);
    });
}

void Apps::setDefaultTerminal(const QString &appId, const QJSValue &callback)
{
    auto done = reply(callback);
    QPointer<Apps> self(this);
    AppsConnection::instance()->setDefaultTerminal(appId, this, [self, done](const QString &error) {
        if (self)
            self->refreshTerminals();
        done(error);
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
