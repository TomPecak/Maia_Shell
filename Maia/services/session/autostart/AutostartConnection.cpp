#include "AutostartConnection.h"

#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QPointer>
#include <QTimer>

namespace MaiaAutostart {

namespace C = Contract;

namespace {

AutostartConnection *s_instance = nullptr;

QString toQString(capnp::Text::Reader text)
{
    return QString::fromUtf8(text.cStr(), int(text.size()));
}

EntryData::Origin toOrigin(C::Origin origin)
{
    switch (origin) {
    case C::Origin::USER:
        return EntryData::Origin::User;
    case C::Origin::CHANGED:
        return EntryData::Origin::Changed;
    case C::Origin::SYSTEM:
        break;
    }
    return EntryData::Origin::System;
}

EntryData readEntry(C::Entry::Reader e)
{
    EntryData entry;
    entry.id = toQString(e.getId());
    entry.name = toQString(e.getName());
    entry.comment = toQString(e.getComment());
    entry.icon = toQString(e.getIcon());
    entry.command = toQString(e.getCommand());
    entry.origin = toOrigin(e.getOrigin());
    entry.enabled = e.getEnabled();
    entry.appliesHere = e.getAppliesHere();
    entry.partOfSession = e.getPartOfSession();
    entry.background = e.getBackground();
    return entry;
}

QString errorOf(C::Result::Reader result)
{
    if (result.getError() == C::ErrorCode::NONE)
        return {};
    const QString message = toQString(result.getMessage());
    return message.isEmpty() ? QStringLiteral("It did not work") : message;
}

} // namespace

class EntriesListenerImpl final : public C::EntriesListener::Server
{
public:
    explicit EntriesListenerImpl(AutostartConnection *connection)
        : m_connection(connection)
    {
    }

protected:
    kj::Promise<void> entries(EntriesContext context) override
    {
        QList<EntryData> list;
        const auto entries = context.getParams().getEntries();
        list.reserve(entries.size());
        for (auto e : entries)
            list.append(readEntry(e));
        m_connection->toGui([c = m_connection, list = std::move(list)]() mutable { c->setServiceEntries(std::move(list)); });
        return kj::READY_NOW;
    }

private:
    AutostartConnection *m_connection;
};

AutostartConnection::AutostartConnection(const QString &socketPath, QObject *parent)
    : ServiceLink(socketPath, QStringLiteral("Maia.Autostart"), parent)
{
    start();
}

AutostartConnection::~AutostartConnection()
{
    stop();
    if (s_instance == this)
        s_instance = nullptr;
}

AutostartConnection *AutostartConnection::instance()
{
    if (!s_instance) {
        // Lives as long as the application; its thread ends before the application object is gone
        s_instance = new AutostartConnection(defaultSocketPath(), QCoreApplication::instance());
    }
    return s_instance;
}

QString AutostartConnection::defaultSocketPath()
{
    const QString explicitPath = qEnvironmentVariable("MAIA_AUTOSTART_SOCKET");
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
        name = QStringLiteral("autostart-") + name.mid(8);
    } else {
        if (name.endsWith(QLatin1String(".sock")))
            name.chop(5);
        name += QStringLiteral("-autostart.sock");
    }
    return info.dir().filePath(name);
}

void AutostartConnection::setServiceEntries(QList<EntryData> entries)
{
    m_service = std::move(entries);
    update();
}

// What is shown: the service's entries with the switches not yet answered
void AutostartConnection::update()
{
    QList<EntryData> shown = m_service;
    if (!m_pending.isEmpty()) {
        for (EntryData &entry : shown) {
            const auto pending = m_pending.constFind(entry.id);
            if (pending != m_pending.cend())
                entry.enabled = pending->first;
        }
    }
    if (shown == m_entries)
        return;
    m_entries = std::move(shown);
    Q_EMIT entriesChanged();
}

// --- Requests ---

void AutostartConnection::request(QObject *context, Answered done, std::function<kj::Promise<std::pair<QString, QString>>()> send)
{
    if (!isConnected()) {
        QTimer::singleShot(0, context, [done] { done(QStringLiteral("The session service is not running"), QString()); });
        return;
    }
    post([this, ctx = QPointer<QObject>(context), done = std::move(done), send = std::move(send)](kj::TaskSet &tasks) {
        if (!m_autostart)
            return;
        tasks.add(send().then(
            [this, ctx, done](std::pair<QString, QString> answer) {
                toGui([ctx, done, answer] {
                    if (ctx)
                        done(answer.first, answer.second);
                });
            },
            [this, ctx, done](kj::Exception &&e) {
                const QString error = QString::fromUtf8(e.getDescription().cStr());
                toGui([ctx, done, error] {
                    if (ctx)
                        done(error, QString());
                });
            }));
    });
}

void AutostartConnection::setEnabled(const QString &id, bool enabled, QObject *context, Done done)
{
    // Shown at once; what the service answers decides
    if (isConnected()) {
        auto &pending = m_pending[id];
        pending = {enabled, pending.second + 1};
        update();
    }
    request(this, [this, id, enabled, ctx = QPointer<QObject>(context), done = std::move(done)](const QString &error, const QString &) {
        // A later click not answered yet stays shown
        const auto pending = m_pending.find(id);
        if (pending != m_pending.end() && --pending->second <= 0)
            m_pending.erase(pending);
        if (error.isEmpty()) {
            // Done: so until the service's new list, which may come after this answer
            for (EntryData &entry : m_service) {
                if (entry.id == id)
                    entry.enabled = enabled;
            }
        }
        update();
        if (ctx)
            done(error);
    }, [this, id, enabled] {
        auto request = m_autostart->setEnabledRequest();
        request.setId(id.toUtf8().constData());
        request.setEnabled(enabled);
        return request.send().then([](auto response) { return std::pair{errorOf(response.getResult()), QString()}; });
    });
}

void AutostartConnection::addApplication(const QString &application, QObject *context,
                                         std::function<void(const QString &error, const QString &id)> done)
{
    request(context, std::move(done), [this, application] {
        auto request = m_autostart->addApplicationRequest();
        request.setApplication(application.toUtf8().constData());
        return request.send().then([](auto response) { return std::pair{errorOf(response.getResult()), toQString(response.getId())}; });
    });
}

void AutostartConnection::remove(const QString &id, QObject *context, Done done)
{
    request(context, [done = std::move(done)](const QString &error, const QString &) { done(error); }, [this, id] {
        auto request = m_autostart->removeRequest();
        request.setId(id.toUtf8().constData());
        return request.send().then([](auto response) { return std::pair{errorOf(response.getResult()), QString()}; });
    });
}

// --- KJ thread ---

void AutostartConnection::connected(capnp::Capability::Client bootstrap, kj::TaskSet &tasks)
{
    m_autostart = bootstrap.castAs<C::Autostart>();
    auto watch = m_autostart->watchRequest();
    watch.setListener(kj::heap<EntriesListenerImpl>(this));
    auto watched = watch.send();
    // Kept for the whole connection: releasing it would stop the listener
    m_subscription = watched.getSubscription();
    tasks.add(watched.ignoreResult());
}

void AutostartConnection::disconnected()
{
    m_subscription.reset();
    m_autostart.reset();
}

} // namespace MaiaAutostart
