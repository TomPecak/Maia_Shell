#pragma once

// Autostart: what starts at login, for QML (singleton). Changes go to the user's autostart
// directory (~/.config/autostart), as the XDG Autostart Specification has them, so other desktops
// read the same choices; they apply from the next login. The entries are AutostartModel's rows.
//
//   Autostart.setEnabled(id, false)                          // shown at once (AutostartModel)
//   Autostart.addApplication("org.kde.kate.desktop", (error, id) => …)
//   Autostart.remove(id, error => { if (error) … })          // the user's own entries
//   Autostart.ids.includes(appId)                            // in the list? (bindings follow it)

#include <QJSValue>
#include <QObject>
#include <QStringList>
#include <QtQml/qqmlregistration.h>

#include <functional>

class QQmlEngine;
class QJSEngine;

namespace MaiaAutostart {

class Autostart : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    Q_PROPERTY(bool connected READ connected NOTIFY connectedChanged)
    // The ids of all entries, also the ones AutostartModel does not show
    Q_PROPERTY(QStringList ids READ ids NOTIFY idsChanged)
    // The ids of the entries that start at login (turned on, for this desktop)
    Q_PROPERTY(QStringList enabledIds READ enabledIds NOTIFY idsChanged)

public:
    explicit Autostart(QObject *parent = nullptr);
    static Autostart *create(QQmlEngine *, QJSEngine *);

    bool connected() const;
    QStringList ids() const { return m_ids; }
    QStringList enabledIds() const { return m_enabledIds; }

    // callback(error): "" when done
    Q_INVOKABLE void setEnabled(const QString &id, bool enabled, const QJSValue &callback = {});
    // An application (its desktop entry id) to start at login; already an entry: turned on.
    // callback(error, id): the entry's id
    Q_INVOKABLE void addApplication(const QString &appId, const QJSValue &callback = {});
    // An entry of the user's own; one of the system's can only be turned off
    Q_INVOKABLE void remove(const QString &id, const QJSValue &callback = {});

Q_SIGNALS:
    void connectedChanged();
    void idsChanged();

private:
    void updateIds();

    QStringList m_ids;
    QStringList m_enabledIds;
};

} // namespace MaiaAutostart
