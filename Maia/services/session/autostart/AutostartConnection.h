#pragma once

// The connection of a program to the autostart of the session service (autostart.capnp). One per
// process (instance()), shared by Autostart and AutostartModel.
//
// The entries come whole at the start of a connection and again after every change of the
// autostart directories (the service follows them with inotify); they stay while the service is
// away. A switch is shown at once: setEnabled() changes the entry here before the service answers,
// and an error puts back what the service says. Requests are answered in the GUI thread by a
// callback; a `context` object that is gone by then drops the answer.
//
// Socket: $MAIA_AUTOSTART_SOCKET (every process of a session has it), or next to the session's
// socket (the service's rule): session-<id>.sock → autostart-<id>.sock

#include "ServiceLink.h"

#include "autostart.capnp.h"

#include <QHash>
#include <QList>
#include <QString>

#include <functional>
#include <optional>

namespace MaiaAutostart {

struct EntryData {
    enum class Origin { System, User, Changed };

    QString id; // the file name: "org.kde.kate.desktop"
    QString name;
    QString comment;
    QString icon;
    QString command;
    Origin origin = Origin::System;
    bool enabled = true;
    bool appliesHere = true;
    bool partOfSession = false;
    bool background = false; // a background service (a daemon, a helper), not an application

    bool operator==(const EntryData &) const = default;
};

} // namespace MaiaAutostart

// Only implicitly shared Qt values: moved in memory at once in a list
Q_DECLARE_TYPEINFO(MaiaAutostart::EntryData, Q_RELOCATABLE_TYPE);

namespace MaiaAutostart {

class AutostartConnection final : public ServiceLink
{
    Q_OBJECT

public:
    explicit AutostartConnection(const QString &socketPath, QObject *parent = nullptr);
    ~AutostartConnection() override;

    static AutostartConnection *instance();
    static QString defaultSocketPath();

    // Sorted by name (the service's order), with the switches not yet answered
    const QList<EntryData> &entries() const { return m_entries; }

    // error "" when done; without a connection: an error at once
    using Done = std::function<void(const QString &error)>;
    void setEnabled(const QString &id, bool enabled, QObject *context, Done done);
    // An application (its desktop entry id) to start at login; done(error, the entry's id)
    void addApplication(const QString &application, QObject *context, std::function<void(const QString &error, const QString &id)> done);
    // An entry of the user's own
    void remove(const QString &id, QObject *context, Done done);

Q_SIGNALS:
    void entriesChanged();

protected:
    void connected(capnp::Capability::Client bootstrap, kj::TaskSet &tasks) override;
    void disconnected() override;

private:
    friend class EntriesListenerImpl;
    void setServiceEntries(QList<EntryData> entries);
    void update();
    // send() in the KJ thread answers (error, id); done in the GUI thread
    using Answered = std::function<void(const QString &error, const QString &id)>;
    void request(QObject *context, Answered done, std::function<kj::Promise<std::pair<QString, QString>>()> send);

    // What the service said last, and what is shown: with the switches not yet answered
    QList<EntryData> m_service;
    QList<EntryData> m_entries;
    // id → (the last value asked for, how many requests are not answered yet)
    QHash<QString, std::pair<bool, int>> m_pending;

    // KJ thread
    std::optional<Contract::Autostart::Client> m_autostart;
    std::optional<Contract::Subscription::Client> m_subscription;
};

} // namespace MaiaAutostart
