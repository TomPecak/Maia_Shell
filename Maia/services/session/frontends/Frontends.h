#pragma once

// Frontends: the frontends of the session, for QML (singleton). Data only: a page or a menu draws
// them (FrontendsModel) and words them; a frontend's look is its own.
//
//   Repeater { model: Frontends.installed
//              delegate: MenuItem { text: model.name; checked: model.active
//                                   onClicked: Frontends.switchTo(model.frontendId) } }
//   Frontends.switchTo(id, error => { if (error) … })   // answered once the switch has ended
//
// A switch starts the shell of the new frontend in a process of its own and ends the one of the
// old frontend once the new one is on screen: the shell that asked is usually gone before the
// answer. A shell that cannot show itself is ended and the old one stays (the error says so).

#include "FrontendsModel.h"

#include <QJSValue>
#include <QObject>
#include <QtQml/qqmlregistration.h>

class QQmlEngine;
class QJSEngine;

namespace MaiaFrontends {

class Frontends : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    Q_PROPERTY(bool connected READ connected NOTIFY connectedChanged)
    Q_PROPERTY(MaiaFrontends::FrontendsModel *installed READ installed CONSTANT)
    // The id of the frontend whose shell runs ("org.maia.lumen"; "" none known yet)
    Q_PROPERTY(QString active READ active NOTIFY stateChanged)
    // Its name, in the session's language
    Q_PROPERTY(QString activeName READ activeName NOTIFY stateChanged)
    // A switch under way: the frontend replacing the active one ("" none)
    Q_PROPERTY(QString pending READ pending NOTIFY stateChanged)
    Q_PROPERTY(Phase phase READ phase NOTIFY stateChanged)

public:
    enum Phase {
        None, // the session runs no shell
        Starting, // the shell of the active frontend starts
        Running, // it is on screen
        Switching, // the shell of `pending` starts next to it
    };
    Q_ENUM(Phase)

    explicit Frontends(QObject *parent = nullptr);
    static Frontends *create(QQmlEngine *, QJSEngine *);

    bool connected() const;
    FrontendsModel *installed() const { return m_installed; }
    QString active() const;
    QString activeName() const;
    QString pending() const;
    Phase phase() const;

    // callback(error): "" when the new frontend is on screen
    Q_INVOKABLE void switchTo(const QString &id, const QJSValue &callback = {});

Q_SIGNALS:
    void connectedChanged();
    void stateChanged();

private:
    FrontendsModel *m_installed;
};

} // namespace MaiaFrontends
