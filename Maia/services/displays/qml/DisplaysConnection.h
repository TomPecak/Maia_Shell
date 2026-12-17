#pragma once

// The connection of a process to the displays service (maia-displays-service), over Cap'n Proto.
//
// One per process (instance()), shared by Displays, OutputsModel and DisplayLayout. Cap'n Proto runs
// in its own thread (KJ event loop), so the GUI thread never waits for the service:
//
//   GUI thread                          KJ thread
//   apply() ─────► queue + eventfd ────► request to the service
//   state ◄─────── queued ──────────────── DisplaysListener call from the service
//
// The connection is retried every second while the service is not there (its start, a crash, a
// session without it); the last known state stays meanwhile (connected is false).
//
// Socket: $MAIA_DISPLAYS_SOCKET, or $XDG_RUNTIME_DIR/maia/displays-$WAYLAND_DISPLAY.sock (the same
// rule as the service).

#include <QList>
#include <QObject>
#include <QString>

#include <atomic>
#include <deque>
#include <functional>
#include <map>
#include <mutex>
#include <thread>

namespace MaiaDisplays {

struct KjContext;

// The values of the contract, plain; transforms are the contract's numbers (Transform)
struct ModeInfo {
    quint32 width = 0;
    quint32 height = 0;
    quint32 refresh = 0; // mHz
    bool preferred = false;

    bool operator==(const ModeInfo &) const = default;
};

struct OutputInfo {
    QString id;
    QString name;
    QString description;
    QString make;
    QString model;
    QString serial;
    bool builtIn = false;
    quint32 physicalWidth = 0;
    quint32 physicalHeight = 0;
    QList<ModeInfo> modes;
    bool enabled = false;
    int currentMode = -1;
    int x = 0;
    int y = 0;
    double scale = 1;
    int transform = 0;

    bool operator==(const OutputInfo &) const = default;
};

struct StateInfo {
    bool available = false;
    QString backend;
    bool canConfigure = false;
    QList<OutputInfo> outputs;
    QString primary;
    bool remembered = false;

    bool operator==(const StateInfo &) const = default;
};

struct OutputConfigInfo {
    QString id;
    bool enabled = true;
    quint32 width = 0;
    quint32 height = 0;
    quint32 refresh = 0;
    int x = 0;
    int y = 0;
    double scale = 1;
    int transform = 0;

    bool operator==(const OutputConfigInfo &) const = default;
};

struct LayoutInfo {
    QString primary;
    QList<OutputConfigInfo> outputs;

    bool operator==(const LayoutInfo &) const = default;
};

// The contract's error codes (ErrorCode)
enum class Error { None, NotFound, InvalidArgument, NotSupported, Unavailable, Failed, Cancelled };

class DisplaysConnection final : public QObject
{
    Q_OBJECT

public:
    explicit DisplaysConnection(const QString &socketPath, QObject *parent = nullptr);
    ~DisplaysConnection() override;

    // The connection of this process, created on first use
    static DisplaysConnection *instance();
    static QString defaultSocketPath();

    bool isConnected() const { return m_connected; }
    const StateInfo &state() const { return m_state; }

    // Requests; `done` is called in the GUI thread with the outcome (Unavailable without a connection)
    using Done = std::function<void(Error, const QString &message)>;
    void apply(const LayoutInfo &layout, bool testOnly, Done done);
    void setPrimary(const QString &id, Done done);

Q_SIGNALS:
    void connectedChanged();
    void stateChanged();

private:
    using Task = std::function<void(KjContext &)>;

    friend class Listener;

    void setConnected(bool connected);
    void applyState(const StateInfo &state);
    void run();
    void post(Task task, Done done);
    void wake();
    template<typename F>
    void toGui(F f)
    {
        QMetaObject::invokeMethod(this, std::move(f), Qt::QueuedConnection);
    }

    const QString m_socketPath;
    bool m_connected = false;
    StateInfo m_state;

    std::thread m_thread;
    std::atomic<bool> m_quit{false};
    int m_eventFd = -1;
    std::mutex m_mutex;
    std::deque<std::pair<Task, Done>> m_queue;
};

// The layout the screens have now, as the service reports them
LayoutInfo currentLayout(const StateInfo &state);

} // namespace MaiaDisplays
