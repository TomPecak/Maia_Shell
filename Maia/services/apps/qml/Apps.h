#pragma once

// Apps: the apps service for QML (singleton). What opens a type, opening files and URLs with their
// defaults or with a chosen application, the user's choice of a default.
//
// `window` is the window of the click: its activation token goes to the started application, so
// that the compositor lets it come to the front (asked for at most 300 ms; without one it still
// starts). Data only: names and icons as the desktop entries give them.
//
//   Apps.appsFor("text/plain", (defaultApp, apps) => …)     // apps: [{ id, name, icon, … }]
//   Apps.open([path], window, error => { if (error) … })

#include <QJSValue>
#include <QObject>
#include <QStringList>
#include <QVariantMap>
#include <QWindow>
#include <QtQml/qqmlregistration.h>

#include <functional>

class QQmlEngine;
class QJSEngine;

namespace MaiaApps {

class Apps : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    Q_PROPERTY(bool connected READ connected NOTIFY connectedChanged)
    // Grows when the applications change (installed, removed): bindings on app() use it
    Q_PROPERTY(int revision READ revision NOTIFY appsChanged)
    // The installed terminals ([{ id, name, icon, … }]) and the user's default (an id, "" none),
    // as the service decides them (KDE's choice, $TERMINAL, the usual ones)
    Q_PROPERTY(QVariantList terminals READ terminals NOTIFY terminalsChanged)
    Q_PROPERTY(QString defaultTerminal READ defaultTerminal NOTIFY terminalsChanged)

public:
    explicit Apps(QObject *parent = nullptr);
    static Apps *create(QQmlEngine *, QJSEngine *);

    bool connected() const;
    int revision() const { return m_revision; }
    QVariantList terminals() const { return m_terminals; }
    QString defaultTerminal() const { return m_defaultTerminal; }

    // callback(defaultApp: id or "", apps: [map]): the default first
    Q_INVOKABLE void appsFor(const QString &mimeType, const QJSValue &callback);
    // An application by id as a map ({} unknown)
    Q_INVOKABLE QVariantMap app(const QString &id) const;
    // The first of these ids that is installed ("" none): one choice with its alternatives
    // (["firefox.desktop", "firefox_firefox.desktop"])
    Q_INVOKABLE QString firstInstalled(const QStringList &ids) const;
    // callback(error): "" when done
    Q_INVOKABLE void setDefault(const QString &mimeType, const QString &appId, const QJSValue &callback = {});
    // Each with the default of its type
    Q_INVOKABLE void open(const QStringList &uris, QWindow *window = nullptr, const QJSValue &callback = {});
    // With this application (no uris: just the application)
    Q_INVOKABLE void launch(const QString &appId, const QStringList &uris = {}, QWindow *window = nullptr, const QJSValue &callback = {});
    // The default terminal in this folder; callback(error)
    Q_INVOKABLE void openTerminal(const QString &folder, QWindow *window = nullptr, const QJSValue &callback = {});
    // The user's terminal (kdeglobals: KDE's programs use the same one); callback(error)
    Q_INVOKABLE void setDefaultTerminal(const QString &appId, const QJSValue &callback = {});

Q_SIGNALS:
    void connectedChanged();
    void appsChanged();
    void terminalsChanged();

private:
    void withToken(QWindow *window, const QString &appId, std::function<void(const QString &token)> send);
    std::function<void(const QString &)> reply(const QJSValue &callback);

    void refreshTerminals();

    int m_revision = 0;
    QVariantList m_terminals;
    QString m_defaultTerminal;
};

} // namespace MaiaApps
