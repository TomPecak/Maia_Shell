#include "PinnedApps.h"

#include "AppCatalog.h"

#include <QDebug>

#include <JsFunction.h>

namespace MaiaApps {

PinnedApps::PinnedApps(QObject *parent)
    : AppsModel(parent)
{
    auto *connection = AppsConnection::instance();
    connect(connection, &AppsConnection::pinsChanged, this, [this](const QString &key) {
        if (key == m_key)
            update();
    });
    // Installed or removed: the rows and the launcher URLs (the ids stay)
    connect(connection, &AppsConnection::appsChanged, this, &PinnedApps::update);
}

void PinnedApps::componentComplete()
{
    m_complete = true;
    watch();
}

void PinnedApps::setScope(Scope scope)
{
    if (m_scope == scope)
        return;
    m_scope = scope;
    Q_EMIT listChanged();
    watch();
}

void PinnedApps::setFrontend(const QString &frontend)
{
    if (m_frontend == frontend)
        return;
    m_frontend = frontend;
    Q_EMIT listChanged();
    watch();
}

void PinnedApps::setPanel(const QString &panel)
{
    if (m_panel == panel)
        return;
    m_panel = panel;
    Q_EMIT listChanged();
    watch();
}

void PinnedApps::setDefaults(const QVariantList &defaults)
{
    if (m_defaults == defaults)
        return;
    m_defaults = defaults;
    Q_EMIT defaultsChanged();
}

// The list named now, watched (the connection shares one subscription per list)
void PinnedApps::watch()
{
    if (!m_complete)
        return;
    QString key;
    if (!m_panel.isEmpty() && (m_scope == Global || !m_frontend.isEmpty())) {
        PinListName name;
        name.scope = m_scope == Global ? PinListName::Scope::Global : PinListName::Scope::Frontend;
        name.frontend = m_scope == Global ? QString() : m_frontend;
        name.panel = m_panel;
        QList<QStringList> defaults;
        for (const QVariant &entry : std::as_const(m_defaults)) {
            const QStringList group = entry.canConvert<QStringList>() && entry.typeId() != QMetaType::QString
                ? entry.toStringList()
                : QStringList{entry.toString()};
            if (!group.isEmpty())
                defaults.append(group);
        }
        key = AppsConnection::instance()->watchPins(name, defaults);
    } else {
        qWarning().noquote() << "[Maia.Apps] PinnedApps: a list needs a panel, and a frontend for scope Frontend";
    }
    if (key == m_key)
        return;
    m_key = key;
    update();
}

void PinnedApps::update()
{
    const QStringList ids = m_key.isEmpty() ? QStringList() : AppsConnection::instance()->pins(m_key);
    const bool idsChange = ids != m_ids;
    m_ids = ids;
    rebuild();
    QStringList urls;
    const auto catalog = AppsConnection::instance()->catalog();
    for (const QString &id : std::as_const(m_ids)) {
        if (catalog->indexOf(id) >= 0)
            urls.append(QStringLiteral("applications:") + id);
    }
    if (idsChange)
        Q_EMIT idsChanged();
    if (urls != m_launcherUrls) {
        m_launcherUrls = urls;
        Q_EMIT launcherUrlsChanged();
    }
}

QStringList PinnedApps::ids() const
{
    return m_ids;
}

QList<int> PinnedApps::rows(const AppCatalog &catalog) const
{
    const AppCatalog::Query query = AppCatalog::query(filter());
    if (query.isEmpty() && onlyMatches())
        return {};
    QList<int> out;
    for (const QString &id : m_ids) {
        const int index = catalog.indexOf(id);
        // Not installed (any more): no row, it stays pinned
        if (index >= 0 && catalog.rank(index, query) >= 0 && !out.contains(index))
            out.append(index);
    }
    return out;
}

std::function<void(const QString &)> PinnedApps::reply(const QJSValue &callback, const char *what, const QString &appId)
{
    // Through the connection's thread: the JS function only as a JsFunction
    return [callback = JsFunction(callback), what, appId](const QString &error) {
        if (!error.isEmpty())
            qWarning().noquote() << "[Maia.Apps]" << what << appId << ":" << error;
        if (!callback.isCallable())
            return;
        const QJSValue result = callback.call({error});
        if (result.isError())
            qWarning().noquote() << "[Maia.Apps] callback:" << result.toString();
    };
}

void PinnedApps::pin(const QString &appId, const QString &before, const QJSValue &callback)
{
    if (m_key.isEmpty()) {
        reply(callback, "not pinned (no list):", appId)(QStringLiteral("The list has no name"));
        return;
    }
    AppsConnection::instance()->pin(m_key, appId, before, this, reply(callback, "not pinned:", appId));
}

void PinnedApps::unpin(const QString &appId, const QJSValue &callback)
{
    if (m_key.isEmpty()) {
        reply(callback, "not unpinned (no list):", appId)(QStringLiteral("The list has no name"));
        return;
    }
    AppsConnection::instance()->unpin(m_key, appId, this, reply(callback, "not unpinned:", appId));
}

} // namespace MaiaApps
