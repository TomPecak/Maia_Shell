#include "AudioConnection.h"

#include "audio.capnp.h"

#include <capnp/rpc-twoparty.h>
#include <kj/async-io.h>
#include <kj/async-unix.h>

#include <QCoreApplication>
#include <QDebug>
#include <QDir>

#include <sys/eventfd.h>
#include <unistd.h>

namespace C = MaiaAudio::Contract;

namespace MaiaAudio {

// What exists only in the KJ thread, for one connection
struct KjContext {
    C::AudioService::Client service;
    kj::TaskSet &tasks;
};

namespace {

QString toQString(capnp::Text::Reader text)
{
    return QString::fromUtf8(text.begin(), qsizetype(text.size()));
}

QList<DeviceInfo> toDevices(capnp::List<C::Device>::Reader list)
{
    QList<DeviceInfo> devices;
    for (auto d : list) {
        DeviceInfo device;
        device.id = toQString(d.getId());
        device.name = toQString(d.getName());
        device.origin = toQString(d.getOrigin());
        device.kind = int(d.getKind());
        device.available = d.getAvailable();
        device.volume = d.getVolume();
        device.muted = d.getMuted();
        device.isDefault = d.getIsDefault();
        device.card = toQString(d.getCard());
        device.active = d.getActive();
        for (auto profile : d.getProfiles())
            device.profiles.append(toQString(profile));
        devices.append(device);
    }
    return devices;
}

StateInfo toState(C::State::Reader s)
{
    StateInfo state;
    state.available = s.getAvailable();
    state.server = toQString(s.getServer());
    state.outputs = toDevices(s.getOutputs());
    state.inputs = toDevices(s.getInputs());
    state.maxVolume = s.getMaxVolume();
    state.overAmplification = s.getOverAmplification();
    for (auto st : s.getStreams()) {
        StreamInfo stream;
        stream.id = st.getId();
        stream.appName = toQString(st.getAppName());
        stream.appId = toQString(st.getAppId());
        stream.iconName = toQString(st.getIconName());
        stream.binary = toQString(st.getBinary());
        stream.title = toQString(st.getTitle());
        stream.device = toQString(st.getDevice());
        stream.volume = st.getVolume();
        stream.muted = st.getMuted();
        stream.paused = st.getPaused();
        state.streams.append(stream);
    }
    for (auto c : s.getCards()) {
        CardInfo card;
        card.name = toQString(c.getName());
        card.description = toQString(c.getDescription());
        card.activeProfile = toQString(c.getActiveProfile());
        for (auto p : c.getProfiles())
            card.profiles.append({toQString(p.getName()), toQString(p.getDescription()), p.getAvailable()});
        state.cards.append(card);
    }
    return state;
}

Error toError(C::ErrorCode code)
{
    switch (code) {
    case C::ErrorCode::NONE: return Error::None;
    case C::ErrorCode::NOT_FOUND: return Error::NotFound;
    case C::ErrorCode::INVALID_ARGUMENT: return Error::InvalidArgument;
    case C::ErrorCode::UNAVAILABLE: return Error::Unavailable;
    case C::ErrorCode::FAILED: return Error::Failed;
    }
    return Error::Failed;
}

class LogErrors final : public kj::TaskSet::ErrorHandler
{
public:
    void taskFailed(kj::Exception &&exception) override
    {
        qWarning() << "[Maia.Audio]" << exception.getDescription().cStr();
    }
};

} // namespace

// The service's calls, in the KJ thread: the state goes to the GUI thread
class Listener final : public C::Listener::Server
{
public:
    explicit Listener(AudioConnection *connection)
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
    AudioConnection *m_connection;
};

AudioConnection::AudioConnection(const QString &socketPath, QObject *parent)
    : QObject(parent)
    , m_socketPath(socketPath)
    , m_eventFd(::eventfd(0, EFD_CLOEXEC | EFD_NONBLOCK))
{
    m_thread = std::thread([this] { run(); });
}

AudioConnection::~AudioConnection()
{
    m_quit = true;
    wake();
    if (m_thread.joinable())
        m_thread.join();
    if (m_eventFd >= 0)
        ::close(m_eventFd);
}

AudioConnection *AudioConnection::instance()
{
    static AudioConnection *connection = new AudioConnection(defaultSocketPath(), QCoreApplication::instance());
    return connection;
}

QString AudioConnection::defaultSocketPath()
{
    const QString path = qEnvironmentVariable("MAIA_AUDIO_SOCKET");
    if (!path.isEmpty())
        return path;
    QString runtime = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (runtime.isEmpty())
        runtime = QDir::tempPath();
    return runtime + QStringLiteral("/maia/audio.sock");
}

void AudioConnection::setConnected(bool connected)
{
    if (m_connected == connected)
        return;
    m_connected = connected;
    if (!connected) {
        // Requests on their way answer Unavailable; nothing waits any more
        m_deviceVolumes.clear();
        m_streamVolumes.clear();
        updateShown();
        Q_EMIT stateChanged();
    }
    Q_EMIT connectedChanged();
}

void AudioConnection::applyState(const StateInfo &state)
{
    // A volume whose answer came: this state has it (or what the server made of it)
    const auto settle = [](auto &pending) {
        for (auto it = pending.begin(); it != pending.end();) {
            if (it->answered && !it->inFlight && !it->waiting)
                it = pending.erase(it);
            else
                ++it;
        }
    };
    settle(m_deviceVolumes);
    settle(m_streamVolumes);
    m_state = state;
    const StateInfo before = m_shown;
    updateShown();
    if (m_shown != before)
        Q_EMIT stateChanged();
}

void AudioConnection::updateShown()
{
    m_shown = m_state;
    for (QList<DeviceInfo> *devices : {&m_shown.outputs, &m_shown.inputs}) {
        for (DeviceInfo &d : *devices) {
            if (auto it = m_deviceVolumes.constFind(d.id); it != m_deviceVolumes.cend())
                d.volume = it->shown;
        }
    }
    for (StreamInfo &s : m_shown.streams) {
        if (auto it = m_streamVolumes.constFind(s.id); it != m_streamVolumes.cend())
            s.volume = it->shown;
    }
}

void AudioConnection::wake()
{
    const uint64_t one = 1;
    [[maybe_unused]] auto written = ::write(m_eventFd, &one, sizeof(one));
}

void AudioConnection::post(Task task, Done done)
{
    {
        std::lock_guard lock(m_mutex);
        m_queue.emplace_back(std::move(task), std::move(done));
    }
    wake();
}

template<typename Request>
void AudioConnection::request(Request makeRequest, Done done)
{
    auto report = [this, done](Error error, const QString &message) {
        toGui([done, error, message] {
            if (done)
                done(error, message);
        });
    };
    post(
        [makeRequest = std::move(makeRequest), report](KjContext &c) {
            c.tasks.add(makeRequest(c.service).send().then(
                [report](auto &&response) {
                    auto result = response.getResult();
                    report(toError(result.getError()), toQString(result.getMessage()));
                },
                [report](kj::Exception &&exception) { report(Error::Unavailable, QString::fromUtf8(exception.getDescription().cStr())); }));
        },
        done);
}

void AudioConnection::setDefault(const QString &id, Done done)
{
    request(
        [id](C::AudioService::Client &s) {
            auto r = s.setDefaultRequest();
            r.setId(id.toStdString());
            return r;
        },
        std::move(done));
}

void AudioConnection::setVolume(const QString &id, float volume)
{
    Pending &pending = m_deviceVolumes[id];
    pending.shown = volume;
    pending.waiting = volume;
    pending.answered = false;
    updateShown();
    Q_EMIT stateChanged();
    if (!pending.inFlight)
        sendDeviceVolume(id);
}

void AudioConnection::sendDeviceVolume(const QString &id)
{
    Pending &pending = m_deviceVolumes[id];
    const float volume = pending.waiting.value_or(pending.shown);
    pending.waiting.reset();
    pending.inFlight = true;
    request(
        [id, volume](C::AudioService::Client &s) {
            auto r = s.setVolumeRequest();
            r.setId(id.toStdString());
            r.setVolume(volume);
            return r;
        },
        [this, id](Error error, const QString &message) {
            auto it = m_deviceVolumes.find(id);
            if (it == m_deviceVolumes.end())
                return;
            it->inFlight = false;
            if (error != Error::None)
                Q_EMIT requestFailed(message);
            if (it->waiting)
                sendDeviceVolume(id);
            else
                it->answered = true;
        });
}

void AudioConnection::setMuted(const QString &id, bool muted, Done done)
{
    request(
        [id, muted](C::AudioService::Client &s) {
            auto r = s.setMutedRequest();
            r.setId(id.toStdString());
            r.setMuted(muted);
            return r;
        },
        std::move(done));
}

void AudioConnection::stepVolume(int steps, Done done)
{
    request(
        [steps](C::AudioService::Client &s) {
            auto r = s.stepVolumeRequest();
            r.setSteps(int8_t(std::clamp(steps, -100, 100)));
            return r;
        },
        std::move(done));
}

void AudioConnection::setStreamVolume(quint32 id, float volume)
{
    Pending &pending = m_streamVolumes[id];
    pending.shown = volume;
    pending.waiting = volume;
    pending.answered = false;
    updateShown();
    Q_EMIT stateChanged();
    if (!pending.inFlight)
        sendStreamVolume(id);
}

void AudioConnection::sendStreamVolume(quint32 id)
{
    Pending &pending = m_streamVolumes[id];
    const float volume = pending.waiting.value_or(pending.shown);
    pending.waiting.reset();
    pending.inFlight = true;
    request(
        [id, volume](C::AudioService::Client &s) {
            auto r = s.setStreamVolumeRequest();
            r.setId(id);
            r.setVolume(volume);
            return r;
        },
        [this, id](Error error, const QString &message) {
            auto it = m_streamVolumes.find(id);
            if (it == m_streamVolumes.end())
                return;
            it->inFlight = false;
            if (error != Error::None)
                Q_EMIT requestFailed(message);
            if (it->waiting)
                sendStreamVolume(id);
            else
                it->answered = true;
        });
}

void AudioConnection::setStreamMuted(quint32 id, bool muted, Done done)
{
    request(
        [id, muted](C::AudioService::Client &s) {
            auto r = s.setStreamMutedRequest();
            r.setId(id);
            r.setMuted(muted);
            return r;
        },
        std::move(done));
}

void AudioConnection::moveStream(quint32 id, const QString &device, Done done)
{
    request(
        [id, device](C::AudioService::Client &s) {
            auto r = s.moveStreamRequest();
            r.setId(id);
            r.setDevice(device.toStdString());
            return r;
        },
        std::move(done));
}

void AudioConnection::setProfile(const QString &card, const QString &profile, Done done)
{
    request(
        [card, profile](C::AudioService::Client &s) {
            auto r = s.setProfileRequest();
            r.setCard(card.toStdString());
            r.setProfile(profile.toStdString());
            return r;
        },
        std::move(done));
}

void AudioConnection::setOverAmplification(bool enabled, Done done)
{
    request(
        [enabled](C::AudioService::Client &s) {
            auto r = s.setOverAmplificationRequest();
            r.setEnabled(enabled);
            return r;
        },
        std::move(done));
}

void AudioConnection::run()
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

            auto service = client.bootstrap().castAs<C::AudioService>();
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
            qInfo() << "[Maia.Audio] connected to" << m_socketPath;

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
                        qWarning() << "[Maia.Audio]" << exception.getDescription().cStr();
                    }
                }
                wakeObserver.whenBecomesReadable().exclusiveJoin(disconnect.addBranch()).wait(io.waitScope);
                drainWake();
            }
        } catch (const kj::Exception &exception) {
            if (!reportedFailure)
                qWarning() << "[Maia.Audio] no audio service at" << m_socketPath << ":" << exception.getDescription().cStr();
            reportedFailure = true;
        }

        if (wasConnected) {
            toGui([this] { setConnected(false); });
            qInfo() << "[Maia.Audio] disconnected, retrying";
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
                    done(Error::Unavailable, QStringLiteral("no audio service"));
            });
        }
        if (m_quit)
            break;
        io.provider->getTimer().afterDelay(1 * kj::SECONDS).exclusiveJoin(wakeObserver.whenBecomesReadable()).wait(io.waitScope);
        drainWake();
    }
}

} // namespace MaiaAudio
