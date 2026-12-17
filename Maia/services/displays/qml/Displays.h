#pragma once

// Displays: the screens and the primary one, for the shells (QML singleton of Maia.Displays).
//
// The primary screen is where a shell puts its dock, panels and control center; `primaryScreen` is
// the QScreen of it, for LayerShell.Window.screen. Data only: how it looks is the shell's.

#include <QObject>
#include <QPointer>
#include <QScreen>
#include <QtQml/qqmlregistration.h>

#include "OutputsModel.h"

class QQmlEngine;
class QJSEngine;

namespace MaiaDisplays {

class Displays : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    // The service answers
    Q_PROPERTY(bool connected READ connected NOTIFY connectedChanged)
    // It has the compositor's screens
    Q_PROPERTY(bool available READ available NOTIFY stateChanged)
    // The screens can be arranged (apply, setPrimary); false when the compositor has no protocol for it
    Q_PROPERTY(bool canConfigure READ canConfigure NOTIFY stateChanged)
    // The layout of this set of screens is the one the user chose (else the default); always under
    // KWin, which keeps its layouts itself
    Q_PROPERTY(bool remembered READ remembered NOTIFY stateChanged)
    Q_PROPERTY(QString backend READ backend NOTIFY stateChanged)
    // The id of the primary screen; its connector ("DP-1") and its QScreen
    Q_PROPERTY(QString primary READ primary NOTIFY stateChanged)
    Q_PROPERTY(QString primaryName READ primaryName NOTIFY stateChanged)
    Q_PROPERTY(QScreen *primaryScreen READ primaryScreen NOTIFY primaryScreenChanged)
    Q_PROPERTY(MaiaDisplays::OutputsModel *outputs READ outputs CONSTANT)

public:
    explicit Displays(QObject *parent = nullptr);
    static Displays *create(QQmlEngine *, QJSEngine *);

    bool connected() const;
    bool available() const;
    bool canConfigure() const;
    bool remembered() const;
    QString backend() const;
    QString primary() const;
    QString primaryName() const;
    QScreen *primaryScreen() const { return m_primaryScreen; }
    OutputsModel *outputs() const { return m_outputs; }

    // The QScreen of a screen by its id (null: not connected, or Qt does not know it yet)
    Q_INVOKABLE QScreen *screenFor(const QString &id) const;

    // Makes a screen the primary one (remembered for this set of screens: by the service, or by KWin)
    Q_INVOKABLE void setPrimary(const QString &id);

Q_SIGNALS:
    void connectedChanged();
    void stateChanged();
    void primaryScreenChanged();
    // A request failed: its words, for logs
    void requestFailed(const QString &message);

private:
    void updatePrimaryScreen();

    OutputsModel *m_outputs;
    QPointer<QScreen> m_primaryScreen;
};

} // namespace MaiaDisplays
