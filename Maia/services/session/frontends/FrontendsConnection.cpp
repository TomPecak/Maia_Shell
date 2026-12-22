#include "FrontendsConnection.h"
#include "ShellReport.h"

#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QPointer>
#include <QTimer>

namespace MaiaFrontends {

namespace C = Contract;

namespace {

FrontendsConnection *s_instance = nullptr;

QString toQString(capnp::Text::Reader text)
{
    return QString::fromUtf8(text.cStr(), int(text.size()));
}

StateData::Phase toPhase(C::Phase phase)
{
    switch (phase) {
    case C::Phase::STARTING:
        return StateData::Phase::Starting;
    case C::Phase::RUNNING:
        return StateData::Phase::Running;
    case C::Phase::SWITCHING:
        return StateData::Phase::Switching;
    case C::Phase::NONE:
        break;
    }
    return StateData::Phase::None;
}

StateData readState(C::State::Reader s)
{
    StateData state;
    const auto frontends = s.getFrontends();
    state.frontends.reserve(int(frontends.size()));
    for (auto f : frontends) {
        FrontendData frontend;
        frontend.id = toQString(f.getId());
        frontend.name = toQString(f.getName());
        frontend.description = toQString(f.getDescription());
        frontend.icon = toQString(f.getIcon());
        frontend.preview = toQString(f.getPreview());
        for (auto formFactor : f.getFormFactors())
            frontend.formFactors.append(toQString(formFactor));
        frontend.version = toQString(f.getVersion());
        frontend.directory = toQString(f.getDirectory());
        state.frontends.append(std::move(frontend));
    }
    state.active = toQString(s.getActive());
    state.pending = toQString(s.getPending());
    state.phase = toPhase(s.getPhase());
    return state;
}

QString errorOf(C::Result::Reader result)
{
    if (result.getError() == C::ErrorCode::NONE)
        return {};
    const QString message = toQString(result.getMessage());
    return message.isEmpty() ? QStringLiteral("It did not work") : message;
}

} // namespace

class ListenerImpl final : public C::Listener::Server
{
public:
    explicit ListenerImpl(FrontendsConnection *connection)
        : m_connection(connection)
    {
    }

protected:
    kj::Promise<void> changed(ChangedContext context) override
    {
        StateData state = readState(context.getParams().getState());
        m_connection->toGui([c = m_connection, state = std::move(state)]() mutable { c->setState(std::move(state)); });
        return kj::READY_NOW;
    }

private:
    FrontendsConnection *m_connection;
};

FrontendsConnection::FrontendsConnection(const QString &socketPath, QObject *parent)
    : ServiceLink(socketPath, QStringLiteral("Maia.Frontends"), parent)
{
    // A new connection (the first one, or after the service was away): this shell's report again
    connect(this, &ServiceLink::connectedChanged, this, [this] {
        if (isConnected())
            sendShown();
    });
    start();
}

FrontendsConnection::~FrontendsConnection()
{
    stop();
    if (s_instance == this)
        s_instance = nullptr;
}

FrontendsConnection *FrontendsConnection::instance()
{
    if (!s_instance) {
        // Lives as long as the application; its thread ends before the application object is gone
        s_instance = new FrontendsConnection(defaultSocketPath(), QCoreApplication::instance());
    }
    return s_instance;
}

QString FrontendsConnection::defaultSocketPath()
{
    const QString explicitPath = qEnvironmentVariable("MAIA_FRONTENDS_SOCKET");
    if (!explicitPath.isEmpty())
        return explicitPath;
    // Next to the session's socket, as the service puts it
    QString session = qEnvironmentVariable("MAIA_SESSION_SOCKET");
    if (session.isEmpty()) {
        QString runtime = qEnvironmentVariable("XDG_RUNTIME_DIR");
        if (runtime.isEmpty())
            runtime = QDir::tempPath();
        session = runtime + QStringLiteral("/maia/session-") + qEnvironmentVariable("XDG_SESSION_ID") + QStringLiteral(".sock");
    }
    const QFileInfo info(session);
    QString name = info.fileName();
    if (name.startsWith(QLatin1String("session-"))) {
        name = QStringLiteral("frontends-") + name.mid(8);
    } else {
        if (name.endsWith(QLatin1String(".sock")))
            name.chop(5);
        name += QStringLiteral("-frontends.sock");
    }
    return info.dir().filePath(name);
}

void FrontendsConnection::setState(StateData state)
{
    if (state == m_state)
        return;
    m_state = std::move(state);
    Q_EMIT stateChanged();
}

void FrontendsConnection::switchTo(const QString &id, QObject *context, Done done)
{
    if (!isConnected()) {
        QTimer::singleShot(0, context, [done] { done(QStringLiteral("The session service is not running")); });
        return;
    }
    post([this, id, ctx = QPointer<QObject>(context), done = std::move(done)](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        auto request = m_service->switchToRequest();
        request.setId(id.toUtf8().constData());
        tasks.add(request.send().then(
            [this, ctx, done](auto response) {
                const QString error = errorOf(response.getResult());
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

void FrontendsConnection::reportShown(const QString &frontend)
{
    m_shown = frontend;
    if (isConnected())
        sendShown();
}

void FrontendsConnection::sendShown()
{
    if (m_shown.isEmpty())
        return;
    post([this, frontend = m_shown, pid = quint32(QCoreApplication::applicationPid())](kj::TaskSet &tasks) {
        if (!m_service)
            return;
        auto request = m_service->shownRequest();
        request.setFrontend(frontend.toUtf8().constData());
        request.setPid(pid);
        tasks.add(request.send().ignoreResult());
    });
}

void reportShown(const QString &frontend)
{
    FrontendsConnection::instance()->reportShown(frontend);
}

// --- KJ thread ---

void FrontendsConnection::connected(capnp::Capability::Client bootstrap, kj::TaskSet &tasks)
{
    m_service = bootstrap.castAs<C::FrontendsService>();
    auto watch = m_service->watchRequest();
    watch.setListener(kj::heap<ListenerImpl>(this));
    auto watched = watch.send();
    // Kept for the whole connection: releasing it would stop the listener
    m_subscription = watched.getSubscription();
    tasks.add(watched.ignoreResult());
}

void FrontendsConnection::disconnected()
{
    m_subscription.reset();
    m_service.reset();
}

} // namespace MaiaFrontends
