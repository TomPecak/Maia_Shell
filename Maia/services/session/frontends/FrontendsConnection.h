#pragma once

// The connection of a program to the frontends of the session service (frontends.capnp). One per
// process (instance()), shared by Frontends and FrontendsModel, and used by the shell
// (appMaiaServer) to say that its frontend is on screen.
//
// The state comes whole at the start of a connection and again after every change (a switch, a
// shell started again); it stays while the service is away. A switch is answered in the GUI thread
// by a callback once it has ended; a `context` object that is gone by then drops the answer (the
// shell that asked for a switch is usually ended before it).
//
// Socket: $MAIA_FRONTENDS_SOCKET (every process of a session has it), or next to the session's
// socket (the service's rule): session-<id>.sock → frontends-<id>.sock

#include "ServiceLink.h"

#include "frontends.capnp.h"

#include <QList>
#include <QString>
#include <QStringList>

#include <functional>
#include <optional>

namespace MaiaFrontends {

struct FrontendData {
    QString id; // "org.maia.lumen"
    QString name;
    QString description;
    QString icon; // an icon name, or an absolute path
    QString preview; // an absolute path ("" none)
    QStringList formFactors;
    QString version;
    QString directory;

    bool operator==(const FrontendData &) const = default;
};

} // namespace MaiaFrontends

// Only implicitly shared Qt values: moved in memory at once in a list
Q_DECLARE_TYPEINFO(MaiaFrontends::FrontendData, Q_RELOCATABLE_TYPE);

namespace MaiaFrontends {

struct StateData {
    enum class Phase { None, Starting, Running, Switching };

    QList<FrontendData> frontends; // by name
    QString active;
    QString pending;
    Phase phase = Phase::None;

    bool operator==(const StateData &) const = default;
};

class FrontendsConnection final : public ServiceLink
{
    Q_OBJECT

public:
    explicit FrontendsConnection(const QString &socketPath, QObject *parent = nullptr);
    ~FrontendsConnection() override;

    static FrontendsConnection *instance();
    static QString defaultSocketPath();

    const StateData &state() const { return m_state; }

    // error "" when done; without a connection: an error at once
    using Done = std::function<void(const QString &error)>;
    void switchTo(const QString &id, QObject *context, Done done);

    // The shell: its frontend (its MAIA_FRONTEND) is on screen. Sent when connected, and again
    // after a new connection; the session service checks it against the pid of this process.
    void reportShown(const QString &frontend);

Q_SIGNALS:
    void stateChanged();

protected:
    void connected(capnp::Capability::Client bootstrap, kj::TaskSet &tasks) override;
    void disconnected() override;

private:
    friend class ListenerImpl;
    void setState(StateData state);
    void sendShown();

    StateData m_state;
    // The frontend this shell said is on screen ("" none)
    QString m_shown;

    // KJ thread
    std::optional<Contract::FrontendsService::Client> m_service;
    std::optional<Contract::Subscription::Client> m_subscription;
};

} // namespace MaiaFrontends
