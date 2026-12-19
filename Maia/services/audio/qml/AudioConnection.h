#pragma once

// The connection of a process to the audio service (maia-audio-service), over Cap'n Proto.
//
// One per process (instance()), shared by Audio, DevicesModel and StreamsModel. Cap'n Proto runs in
// its own thread (KJ event loop), so the GUI thread never waits for the service:
//
//   GUI thread                          KJ thread
//   setVolume() ─────► queue + eventfd ────► request to the service
//   state ◄─────────── queued ──────────────── Listener call from the service
//
// A volume being dragged: one request at a time per device or stream, always the latest value
// (the ones in between are dropped), and the state shows the value asked for until the service's
// next state after its answer (a slider does not jump back while the server catches up).
//
// The connection is retried every second while the service is not there; the last known state
// stays meanwhile (connected is false).
//
// Socket: $MAIA_AUDIO_SOCKET, or $XDG_RUNTIME_DIR/maia/audio.sock (the same rule as the service).

#include <QHash>
#include <QList>
#include <QObject>
#include <QString>
#include <QStringList>

#include <atomic>
#include <deque>
#include <functional>
#include <mutex>
#include <optional>
#include <thread>

namespace MaiaAudio {

struct KjContext;

// The values of the contract, plain; kinds are the contract's numbers (DeviceKind)
struct DeviceInfo {
    QString id;
    QString name;
    QString origin;
    int kind = 8;
    bool available = true;
    float volume = 0;
    bool muted = false;
    bool isDefault = false;
    QString card;
    // A device of its card's current profile; false: a port of another profile (chosen, the card
    // switches to it)
    bool active = true;
    // The usable profiles its port is in
    QStringList profiles;
    bool operator==(const DeviceInfo &) const = default;
};

struct StreamInfo {
    quint32 id = 0;
    QString appName;
    QString appId;
    QString iconName;
    QString binary;
    QString title;
    QString device;
    float volume = 0;
    bool muted = false;
    bool paused = false;
    bool operator==(const StreamInfo &) const = default;
};

struct ProfileInfo {
    QString name;
    QString description;
    bool available = true;
    bool operator==(const ProfileInfo &) const = default;
};

struct CardInfo {
    QString name;
    QString description;
    QList<ProfileInfo> profiles;
    QString activeProfile;
    bool operator==(const CardInfo &) const = default;
};

struct StateInfo {
    bool available = false;
    QString server;
    QList<DeviceInfo> outputs;
    QList<DeviceInfo> inputs;
    QList<StreamInfo> streams;
    QList<CardInfo> cards;
    float maxVolume = 1;
    bool overAmplification = false;
    bool operator==(const StateInfo &) const = default;
};

// The contract's error codes (ErrorCode)
enum class Error { None, NotFound, InvalidArgument, Unavailable, Failed };

class AudioConnection final : public QObject
{
    Q_OBJECT

public:
    explicit AudioConnection(const QString &socketPath, QObject *parent = nullptr);
    ~AudioConnection() override;

    // The connection of this process, created on first use
    static AudioConnection *instance();
    static QString defaultSocketPath();

    bool isConnected() const { return m_connected; }
    // The service's state, with the volumes being changed as asked
    const StateInfo &state() const { return m_shown; }

    // Requests; `done` is called in the GUI thread with the outcome (Unavailable without a connection)
    using Done = std::function<void(Error, const QString &message)>;
    void setDefault(const QString &id, Done done = {});
    // Dragged volumes: the latest wins (see above); a refusal is requestFailed()
    void setVolume(const QString &id, float volume);
    void setMuted(const QString &id, bool muted, Done done = {});
    void stepVolume(int steps, Done done = {});
    void setStreamVolume(quint32 id, float volume);
    void setStreamMuted(quint32 id, bool muted, Done done = {});
    void moveStream(quint32 id, const QString &device, Done done = {});
    void setProfile(const QString &card, const QString &profile, Done done = {});
    void setOverAmplification(bool enabled, Done done = {});

Q_SIGNALS:
    void connectedChanged();
    void stateChanged();
    // A volume refused (its words, for logs)
    void requestFailed(const QString &message);

private:
    using Task = std::function<void(KjContext &)>;
    friend class Listener;

    // A volume asked for: the value shown, the one waiting to be sent, whether one is on its way
    // and whether its answer came (the next state then counts)
    struct Pending {
        float shown = 0;
        std::optional<float> waiting;
        bool inFlight = false;
        bool answered = false;
    };

    void setConnected(bool connected);
    void applyState(const StateInfo &state);
    void updateShown();
    void sendDeviceVolume(const QString &id);
    void sendStreamVolume(quint32 id);
    void run();
    void post(Task task, Done done);
    void wake();
    // A request with a Result, from the KJ thread
    template<typename Request>
    void request(Request makeRequest, Done done);

    template<typename F>
    void toGui(F f)
    {
        QMetaObject::invokeMethod(this, std::move(f), Qt::QueuedConnection);
    }

    const QString m_socketPath;
    bool m_connected = false;
    StateInfo m_state;
    StateInfo m_shown;
    QHash<QString, Pending> m_deviceVolumes;
    QHash<quint32, Pending> m_streamVolumes;

    std::thread m_thread;
    std::atomic<bool> m_quit{false};
    int m_eventFd = -1;
    std::mutex m_mutex;
    std::deque<std::pair<Task, Done>> m_queue;
};

} // namespace MaiaAudio
