#pragma once

// PinnedApps: the applications pinned to one of a shell's panels (a taskbar, a dock, a start
// menu), in the user's order, kept by the apps service. The installed ones are the rows, with the
// roles of AppsModel; `launcherUrls` gives them to a TasksModel of Maia.Windows, which shows them
// with the running applications.
//
//   PinnedApps {
//       id: pins
//       scope: PinnedApps.Frontend          // Frontend: this frontend's own; Global: every frontend's
//       frontend: "org.maia.lumen"          // for now each frontend names itself (TODO.md, item 9)
//       panel: "taskbar"                    // the list's name; the same in the same scope: one list
//       defaults: ["org.maia.files.desktop", ["firefox.desktop", "firefox_firefox.desktop"]]
//   }
//   pins.pin(appId)                         // at the end; pin(appId, before): before another one
//   pins.unpin(appId)
//   pins.ids.includes(appId)                // pinned? (bindings follow it)
//
// A change is shown at once, before the service answers; an error puts back what the service says
// (callback(error): "" when done). `defaults` start a list never saved: from each group of
// alternatives the first installed one.

#include "AppsModel.h"

#include <QJSValue>
#include <QQmlParserStatus>

namespace MaiaApps {

class PinnedApps : public AppsModel, public QQmlParserStatus
{
    Q_OBJECT
    QML_ELEMENT
    Q_INTERFACES(QQmlParserStatus)

    Q_PROPERTY(Scope scope READ scope WRITE setScope NOTIFY listChanged)
    Q_PROPERTY(QString frontend READ frontend WRITE setFrontend NOTIFY listChanged)
    Q_PROPERTY(QString panel READ panel WRITE setPanel NOTIFY listChanged)
    // Ids, or lists of alternatives ("firefox.desktop", "firefox_firefox.desktop")
    Q_PROPERTY(QVariantList defaults READ defaults WRITE setDefaults NOTIFY defaultsChanged)
    // Every pinned id, installed or not, in order
    Q_PROPERTY(QStringList ids READ ids NOTIFY idsChanged)
    // The installed ones as launcher URLs ("applications:firefox.desktop"), for TasksModel
    Q_PROPERTY(QStringList launcherUrls READ launcherUrls NOTIFY launcherUrlsChanged)

public:
    enum Scope { Global, Frontend };
    Q_ENUM(Scope)

    explicit PinnedApps(QObject *parent = nullptr);

    Scope scope() const { return m_scope; }
    void setScope(Scope scope);
    QString frontend() const { return m_frontend; }
    void setFrontend(const QString &frontend);
    QString panel() const { return m_panel; }
    void setPanel(const QString &panel);
    QVariantList defaults() const { return m_defaults; }
    void setDefaults(const QVariantList &defaults);
    QStringList ids() const;
    QStringList launcherUrls() const { return m_launcherUrls; }

    Q_INVOKABLE void pin(const QString &appId, const QString &before = {}, const QJSValue &callback = {});
    Q_INVOKABLE void unpin(const QString &appId, const QJSValue &callback = {});

    void classBegin() override {}
    void componentComplete() override;

Q_SIGNALS:
    void listChanged();
    void defaultsChanged();
    void idsChanged();
    void launcherUrlsChanged();

protected:
    QList<int> rows(const AppCatalog &catalog) const override;

private:
    void watch();
    void update();
    std::function<void(const QString &)> reply(const QJSValue &callback, const char *what, const QString &appId);

    Scope m_scope = Frontend;
    QString m_frontend;
    QString m_panel;
    QVariantList m_defaults;
    bool m_complete = false;
    QString m_key; // "" until the list is complete
    QStringList m_ids;
    QStringList m_launcherUrls;
};

} // namespace MaiaApps
