#include "Autostart.h"

#include "AutostartConnection.h"

#include <QDebug>

#include <JsFunction.h>

namespace MaiaAutostart {

namespace {

// Through the connection's thread: the JS function only as a JsFunction
std::function<void(const QString &)> reply(const QJSValue &callback, const char *what, const QString &id)
{
    return [callback = JsFunction(callback), what, id](const QString &error) {
        if (!error.isEmpty())
            qWarning().noquote() << "[Maia.Autostart]" << what << id << ":" << error;
        if (!callback.isCallable())
            return;
        const QJSValue result = callback.call({error});
        if (result.isError())
            qWarning().noquote() << "[Maia.Autostart] callback:" << result.toString();
    };
}

} // namespace

Autostart::Autostart(QObject *parent)
    : QObject(parent)
{
    auto *connection = AutostartConnection::instance();
    connect(connection, &AutostartConnection::connectedChanged, this, &Autostart::connectedChanged);
    connect(connection, &AutostartConnection::entriesChanged, this, &Autostart::updateIds);
    updateIds();
}

Autostart *Autostart::create(QQmlEngine *, QJSEngine *)
{
    return new Autostart;
}

bool Autostart::connected() const
{
    return AutostartConnection::instance()->isConnected();
}

void Autostart::updateIds()
{
    QStringList ids;
    QStringList enabledIds;
    for (const EntryData &entry : AutostartConnection::instance()->entries()) {
        ids.append(entry.id);
        if (entry.enabled && entry.appliesHere)
            enabledIds.append(entry.id);
    }
    if (ids == m_ids && enabledIds == m_enabledIds)
        return;
    m_ids = ids;
    m_enabledIds = enabledIds;
    Q_EMIT idsChanged();
}

void Autostart::setEnabled(const QString &id, bool enabled, const QJSValue &callback)
{
    AutostartConnection::instance()->setEnabled(id, enabled, this, reply(callback, enabled ? "not turned on:" : "not turned off:", id));
}

void Autostart::addApplication(const QString &appId, const QJSValue &callback)
{
    AutostartConnection::instance()->addApplication(appId, this, [callback = JsFunction(callback), appId](const QString &error, const QString &id) {
        if (!error.isEmpty())
            qWarning().noquote() << "[Maia.Autostart] not added:" << appId << ":" << error;
        if (!callback.isCallable())
            return;
        const QJSValue result = callback.call({error, id});
        if (result.isError())
            qWarning().noquote() << "[Maia.Autostart] callback:" << result.toString();
    });
}

void Autostart::remove(const QString &id, const QJSValue &callback)
{
    AutostartConnection::instance()->remove(id, this, reply(callback, "not removed:", id));
}

} // namespace MaiaAutostart
