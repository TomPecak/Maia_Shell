#include "DisplaysConnection.h"

#include "displays.capnp.h"

#include <capnp/rpc-twoparty.h>
#include <kj/async-io.h>
#include <kj/async-unix.h>

#include <QCoreApplication>
#include <QDebug>
#include <QDir>

#include <sys/eventfd.h>
#include <unistd.h>

namespace C = MaiaDisplays::Contract;

namespace MaiaDisplays {

// What exists only in the KJ thread, for one connection
struct KjContext {
    C::DisplaysService::Client service;
    kj::TaskSet &tasks;
};

namespace {

QString toQString(capnp::Text::Reader text)
{
    return QString::fromUtf8(text.begin(), qsizetype(text.size()));
}

StateInfo toState(C::State::Reader s)
{
    StateInfo state;
    state.available = s.getAvailable();
    state.backend = toQString(s.getBackend());
    state.canConfigure = s.getCanConfigure();
    state.primary = toQString(s.getPrimary());
    state.remembered = s.getRemembered();
    for (auto o : s.getOutputs()) {
        OutputInfo output;
        output.id = toQString(o.getId());
        output.name = toQString(o.getName());
        output.description = toQString(o.getDescription());
        output.make = toQString(o.getMake());
        output.model = toQString(o.getModel());
        output.serial = toQString(o.getSerial());
        output.builtIn = o.getBuiltIn();
        output.physicalWidth = o.getPhysicalWidth();
        output.physicalHeight = o.getPhysicalHeight();
        for (auto m : o.getModes())
            output.modes.append({m.getWidth(), m.getHeight(), m.getRefresh(), m.getPreferred()});
        output.enabled = o.getEnabled();
        output.currentMode = o.getCurrentMode();
        output.x = o.getX();
        output.y = o.getY();
        output.scale = o.getScale();
        output.transform = int(o.getTransform());
        state.outputs.append(output);
    }
    return state;
}

void writeLayout(C::Layout::Builder b, const LayoutInfo &layout)
{
    b.setPrimary(layout.primary.toStdString());
    auto outputs = b.initOutputs(unsigned(layout.outputs.size()));
    for (int i = 0; i < layout.outputs.size(); ++i) {
        const OutputConfigInfo &c = layout.outputs.at(i);
        auto o = outputs[unsigned(i)];
        o.setId(c.id.toStdString());
        o.setEnabled(c.enabled);
        auto mode = o.initMode();
        mode.setWidth(c.width);
        mode.setHeight(c.height);
        mode.setRefresh(c.refresh);
        o.setX(c.x);
        o.setY(c.y);
        o.setScale(c.scale);
        o.setTransform(C::Transform(c.transform));
    }
}

class LogErrors final : public kj::TaskSet::ErrorHandler
{
public:
    void taskFailed(kj::Exception &&exception) override
    {
        qWarning() << "[Maia.Displays]" << exception.getDescription().cStr();
    }
};

} // namespace

// The service's calls, in the KJ thread: the state goes to the GUI thread
class Listener final : public C::DisplaysListener::Server
{
public:
    explicit Listener(DisplaysConnection *connection)
        : m_connection(connection)
    {
    }

protected:
    kj::Promise<void> changed(ChangedContext context) override
    {
        StateInfo state = toState(context.getParams().getState());
        m_connection->toGui([connection = m_connection, state = std::move(state)] {
            connection->setConnected(true);
            connection->applyState(state);
        });
        return kj::READY_NOW;
    }

private:
    DisplaysConnection *m_connection;
};

LayoutInfo currentLayout(const StateInfo &state)
{
    LayoutInfo layout;
    layout.primary = state.primary;
    for (const OutputInfo &o : state.outputs) {
        OutputConfigInfo c;
        c.id = o.id;
        c.enabled = o.enabled;
        const ModeInfo mode = o.currentMode >= 0 && o.currentMode < o.modes.size() ? o.modes.at(o.currentMode) : ModeInfo{};
        c.width = mode.width;
        c.height = mode.height;
        c.refresh = mode.refresh;
        c.x = o.x;
        c.y = o.y;
        c.scale = o.scale;
        c.transform = o.transform;
        // A screen that is off keeps its preferred mode for when it is turned on
        if (!o.enabled || c.width == 0) {
            for (const ModeInfo &m : o.modes) {
                if (m.preferred || c.width == 0) {
                    c.width = m.width;
                    c.height = m.height;
                    c.refresh = m.refresh;
                }
            }
        }
        layout.outputs.append(c);
    }
    return layout;
}

DisplaysConnection::DisplaysConnection(const QString &socketPath, QObject *parent)
    : QObject(parent)
    , m_socketPath(socketPath)
    , m_eventFd(::eventfd(0, EFD_CLOEXEC | EFD_NONBLOCK))
{
    m_thread = std::thread([this] { run(); });
}

DisplaysConnection::~DisplaysConnection()
{
    m_quit = true;
    wake();
    if (m_thread.joinable())
        m_thread.join();
    if (m_eventFd >= 0)
        ::close(m_eventFd);
}

DisplaysConnection *DisplaysConnection::instance()
{
    static DisplaysConnection *connection = new DisplaysConnection(defaultSocketPath(), QCoreApplication::instance());
    return connection;
}

QString DisplaysConnection::defaultSocketPath()
{
    const QString path = qEnvironmentVariable("MAIA_DISPLAYS_SOCKET");
    if (!path.isEmpty())
        return path;
    QString runtime = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (runtime.isEmpty())
        runtime = QDir::tempPath();
    QString display = qEnvironmentVariable("WAYLAND_DISPLAY", QStringLiteral("wayland-0"));
    display = display.section(QLatin1Char('/'), -1);
    return runtime + QStringLiteral("/maia/displays-") + display + QStringLiteral(".sock");
}

void DisplaysConnection::setConnected(bool connected)
{
    if (m_connected == connected)
        return;
    m_connected = connected;
    Q_EMIT connectedChanged();
}

void DisplaysConnection::applyState(const StateInfo &state)
{
    if (m_state == state)
        return;
    m_state = state;
    Q_EMIT stateChanged();
}

void DisplaysConnection::wake()
{
    const uint64_t one = 1;
    [[maybe_unused]] auto written = ::write(m_eventFd, &one, sizeof(one));
}

void DisplaysConnection::post(Task task, Done done)
{
    {
        std::lock_guard lock(m_mutex);
        m_queue.emplace_back(std::move(task), std::move(done));
    }
    wake();
}

namespace {

Error toError(C::ErrorCode code)
{
    switch (code) {
    case C::ErrorCode::NONE: return Error::None;
    case C::ErrorCode::NOT_FOUND: return Error::NotFound;
    case C::ErrorCode::INVALID_ARGUMENT: return Error::InvalidArgument;
    case C::ErrorCode::NOT_SUPPORTED: return Error::NotSupported;
    case C::ErrorCode::UNAVAILABLE: return Error::Unavailable;
    case C::ErrorCode::FAILED: return Error::Failed;
    case C::ErrorCode::CANCELLED: return Error::Cancelled;
    }
    return Error::Failed;
}

} // namespace

void DisplaysConnection::apply(const LayoutInfo &layout, bool testOnly, Done done)
{
    auto report = [this, done](Error error, const QString &message) {
        toGui([done, error, message] {
            if (done)
                done(error, message);
        });
    };
    post(
        [layout, testOnly, report](KjContext &c) {
            auto request = c.service.applyRequest();
            writeLayout(request.initLayout(), layout);
            request.setTestOnly(testOnly);
            c.tasks.add(request.send().then(
                [report](auto &&response) {
                    auto result = response.getResult();
                    report(toError(result.getError()), toQString(result.getMessage()));
                },
                [report](kj::Exception &&exception) { report(Error::Unavailable, QString::fromUtf8(exception.getDescription().cStr())); }));
        },
        done);
}

void DisplaysConnection::setPrimary(const QString &id, Done done)
{
    auto report = [this, done](Error error, const QString &message) {
        toGui([done, error, message] {
            if (done)
                done(error, message);
        });
    };
    post(
        [id, report](KjContext &c) {
            auto request = c.service.setPrimaryRequest();
            request.setId(id.toStdString());
            c.tasks.add(request.send().then(
                [report](auto &&response) {
                    auto result = response.getResult();
                    report(toError(result.getError()), toQString(result.getMessage()));
                },
                [report](kj::Exception &&exception) { report(Error::Unavailable, QString::fromUtf8(exception.getDescription().cStr())); }));
        },
        done);
}

void DisplaysConnection::run()
{
    kj::AsyncIoContext io = kj::setupAsyncIo();
    kj::UnixEventPort::FdObserver wakeObserver(io.unixEventPort, m_eventFd, kj::UnixEventPort::FdObserver::OBSERVE_READ);
    auto drainWake = [this] {
        uint64_t value;
        [[maybe_unused]] auto read = ::read(m_eventFd, &value, sizeof(value));
    };
    LogErrors errors;
    bool reportedFailure = false;

    while (!m_quit) {
        bool wasConnected = false;
        try {
            auto address = io.provider->getNetwork()
                               .parseAddress(kj::str("unix:", m_socketPath.toUtf8().constData()))
                               .wait(io.waitScope);
            auto stream = address->connect().wait(io.waitScope);
            capnp::TwoPartyClient client(*stream);
            kj::TaskSet tasks(errors);

            auto service = client.bootstrap().castAs<C::DisplaysService>();
            KjContext context{service, tasks};

            auto watch = service.watchRequest();
            watch.setListener(kj::heap<Listener>(this));
            auto watched = watch.send();
            // Kept for the whole connection: releasing it would stop the listener
            auto subscription = watched.getSubscription();
            tasks.add(watched.ignoreResult());

            bool disconnected = false;
            auto disconnect = client.onDisconnect()
                                  .then([&] { disconnected = true; }, [&](kj::Exception &&) { disconnected = true; })
                                  .fork();

            wasConnected = true;
            reportedFailure = false;
            qInfo() << "[Maia.Displays] connected to" << m_socketPath;

            while (!m_quit && !disconnected) {
                std::deque<std::pair<Task, Done>> queue;
                {
                    std::lock_guard lock(m_mutex);
                    queue.swap(m_queue);
                }
                for (auto &[task, done] : queue) {
                    try {
                        task(context);
                    } catch (const kj::Exception &exception) {
                        qWarning() << "[Maia.Displays]" << exception.getDescription().cStr();
                    }
                }
                wakeObserver.whenBecomesReadable().exclusiveJoin(disconnect.addBranch()).wait(io.waitScope);
                drainWake();
            }
        } catch (const kj::Exception &exception) {
            if (!reportedFailure)
                qWarning() << "[Maia.Displays] no displays service at" << m_socketPath << ":" << exception.getDescription().cStr();
            reportedFailure = true;
        }

        if (wasConnected) {
            toGui([this] { setConnected(false); });
            qInfo() << "[Maia.Displays] disconnected, retrying";
        }
        // Requests made while there is no connection: answered at once
        std::deque<std::pair<Task, Done>> dropped;
        {
            std::lock_guard lock(m_mutex);
            dropped.swap(m_queue);
        }
        for (auto &[task, done] : dropped) {
            toGui([done] {
                if (done)
                    done(Error::Unavailable, QStringLiteral("no displays service"));
            });
        }
        if (m_quit)
            break;
        io.provider->getTimer().afterDelay(1 * kj::SECONDS).exclusiveJoin(wakeObserver.whenBecomesReadable()).wait(io.waitScope);
        drainWake();
    }
}

} // namespace MaiaDisplays
