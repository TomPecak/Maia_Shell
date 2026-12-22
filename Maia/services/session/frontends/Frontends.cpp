#include "Frontends.h"

#include "FrontendsConnection.h"

#include <QDebug>

#include <JsFunction.h>

namespace MaiaFrontends {

Frontends::Frontends(QObject *parent)
    : QObject(parent)
    , m_installed(new FrontendsModel(this))
{
    auto *connection = FrontendsConnection::instance();
    connect(connection, &FrontendsConnection::connectedChanged, this, &Frontends::connectedChanged);
    connect(connection, &FrontendsConnection::stateChanged, this, &Frontends::stateChanged);
}

Frontends *Frontends::create(QQmlEngine *, QJSEngine *)
{
    return new Frontends;
}

bool Frontends::connected() const
{
    return FrontendsConnection::instance()->isConnected();
}

QString Frontends::active() const
{
    return FrontendsConnection::instance()->state().active;
}

QString Frontends::activeName() const
{
    const StateData &state = FrontendsConnection::instance()->state();
    for (const FrontendData &frontend : state.frontends) {
        if (frontend.id == state.active)
            return frontend.name;
    }
    return {};
}

QString Frontends::pending() const
{
    return FrontendsConnection::instance()->state().pending;
}

Frontends::Phase Frontends::phase() const
{
    switch (FrontendsConnection::instance()->state().phase) {
    case StateData::Phase::Starting:
        return Starting;
    case StateData::Phase::Running:
        return Running;
    case StateData::Phase::Switching:
        return Switching;
    case StateData::Phase::None:
        break;
    }
    return None;
}

void Frontends::switchTo(const QString &id, const QJSValue &callback)
{
    // Through the connection's thread: the JS function only as a JsFunction
    FrontendsConnection::instance()->switchTo(id, this, [callback = JsFunction(callback), id](const QString &error) {
        if (!error.isEmpty())
            qWarning().noquote() << "[Maia.Frontends] not switched to" << id << ":" << error;
        if (!callback.isCallable())
            return;
        const QJSValue result = callback.call({error});
        if (result.isError())
            qWarning().noquote() << "[Maia.Frontends] callback:" << result.toString();
    });
}

} // namespace MaiaFrontends
