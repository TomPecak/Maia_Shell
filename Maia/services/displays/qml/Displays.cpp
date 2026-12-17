#include "Displays.h"

#include <QGuiApplication>

#include "DisplaysConnection.h"

namespace MaiaDisplays {

Displays::Displays(QObject *parent)
    : QObject(parent)
    , m_outputs(new OutputsModel(this))
{
    auto *connection = DisplaysConnection::instance();
    connect(connection, &DisplaysConnection::connectedChanged, this, &Displays::connectedChanged);
    connect(connection, &DisplaysConnection::stateChanged, this, [this] {
        Q_EMIT stateChanged();
        updatePrimaryScreen();
    });
    // Qt learns of a screen on its own, maybe after the service told of it
    connect(qGuiApp, &QGuiApplication::screenAdded, this, &Displays::updatePrimaryScreen);
    connect(qGuiApp, &QGuiApplication::screenRemoved, this, &Displays::updatePrimaryScreen);
    updatePrimaryScreen();
}

Displays *Displays::create(QQmlEngine *, QJSEngine *)
{
    return new Displays;
}

bool Displays::connected() const
{
    return DisplaysConnection::instance()->isConnected();
}

bool Displays::available() const
{
    return DisplaysConnection::instance()->state().available;
}

bool Displays::canConfigure() const
{
    const auto *c = DisplaysConnection::instance();
    return c->isConnected() && c->state().canConfigure;
}

bool Displays::remembered() const
{
    return DisplaysConnection::instance()->state().remembered;
}

QString Displays::backend() const
{
    return DisplaysConnection::instance()->state().backend;
}

QString Displays::primary() const
{
    return DisplaysConnection::instance()->state().primary;
}

QString Displays::primaryName() const
{
    const StateInfo &state = DisplaysConnection::instance()->state();
    for (const OutputInfo &o : state.outputs) {
        if (o.id == state.primary)
            return o.name;
    }
    return {};
}

QScreen *Displays::screenFor(const QString &id) const
{
    for (const OutputInfo &o : DisplaysConnection::instance()->state().outputs) {
        if (o.id != id)
            continue;
        for (QScreen *screen : QGuiApplication::screens()) {
            if (screen->name() == o.name)
                return screen;
        }
    }
    return nullptr;
}

void Displays::setPrimary(const QString &id)
{
    DisplaysConnection::instance()->setPrimary(id, [this](Error error, const QString &message) {
        if (error != Error::None)
            Q_EMIT requestFailed(message);
    });
}

void Displays::updatePrimaryScreen()
{
    QScreen *screen = screenFor(primary());
    if (screen == m_primaryScreen)
        return;
    m_primaryScreen = screen;
    Q_EMIT primaryScreenChanged();
}

} // namespace MaiaDisplays
