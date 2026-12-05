#pragma once

// AutostartModel: the autostart entries of the session, for a settings page. Sorted by name.
//
// By default the ones a user decides on: not the ones Maia starts itself as parts of the session
// (showSessionParts), not the ones for other desktops only (showOtherDesktops: OnlyShowIn,
// NotShowIn). kind: all of them, the applications, or the background services (daemons and
// helpers: the service decides, from NoDisplay and the applications of the menus), for a page that
// shows them apart. Made for views that must not stutter: a change (a switch, an entry written by
// another program) changes, moves, inserts and removes only the rows that change, so a view keeps
// its delegates and their icons.
//
//   AutostartModel { id: entries }
//   delegate: Switch { checked: model.enabled; enabled: model.changeable
//                      onToggled: Autostart.setEnabled(model.id, checked) }

#include "AutostartConnection.h"

#include <QAbstractListModel>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

namespace MaiaAutostart {

class AutostartModel : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(Kind kind READ kind WRITE setKind NOTIFY filterChanged)
    Q_PROPERTY(bool showSessionParts READ showSessionParts WRITE setShowSessionParts NOTIFY filterChanged)
    Q_PROPERTY(bool showOtherDesktops READ showOtherDesktops WRITE setShowOtherDesktops NOTIFY filterChanged)
    Q_PROPERTY(int count READ count NOTIFY countChanged)

public:
    enum Role {
        IdRole = Qt::UserRole + 1,
        NameRole,
        CommentRole,
        IconRole,
        CommandRole,
        OriginRole, // "system", "user" (the user's own), "changed" (the system's, changed by the user)
        EnabledRole, // starts at login (where it applies)
        AppliesHereRole, // not for other desktops only
        PartOfSessionRole, // Maia starts it itself
        ChangeableRole, // can be turned on and off
        RemovableRole, // the user's own: can be removed (the system's only turned off)
        BackgroundRole, // a background service, not an application
    };

    enum Kind { AllKinds, Applications, BackgroundServices };
    Q_ENUM(Kind)

    explicit AutostartModel(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    Kind kind() const { return m_kind; }
    void setKind(Kind kind);
    bool showSessionParts() const { return m_showSessionParts; }
    void setShowSessionParts(bool show);
    bool showOtherDesktops() const { return m_showOtherDesktops; }
    void setShowOtherDesktops(bool show);
    int count() const { return int(m_rows.size()); }

    // The entry of a row as a map ({} none)
    Q_INVOKABLE QVariantMap get(int row) const;
    // The row of an entry (-1 not shown)
    Q_INVOKABLE int indexOf(const QString &id) const;

Q_SIGNALS:
    void filterChanged();
    void countChanged();

private:
    void rebuild();
    bool shown(const EntryData &entry) const;
    QVariant value(const EntryData &entry, int role) const;

    QList<EntryData> m_rows;
    Kind m_kind = AllKinds;
    bool m_showSessionParts = false;
    bool m_showOtherDesktops = false;
};

} // namespace MaiaAutostart
