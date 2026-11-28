#pragma once

// One Maia Files process per session: a second start hands its folder to the running one (over a
// local socket, $XDG_RUNTIME_DIR/maia/files-window-$WAYLAND_DISPLAY.sock, not the files service's
// files-$WAYLAND_DISPLAY.sock) and exits; the running one
// opens a window for it, brought to the front with the activation token of the second start.

#include <QObject>

class QLocalServer;

class SingleInstance : public QObject
{
    Q_OBJECT

public:
    explicit SingleInstance(QObject *parent = nullptr);

    // true: this process serves; false: another one runs and got `folder` (this one should exit)
    bool claim(const QString &folder, const QString &activationToken);

Q_SIGNALS:
    // Another start asked for a window on this folder ("" = the default one)
    void activationRequested(const QString &folder, const QString &activationToken);

private:
    static QString socketPath();

    QLocalServer *m_server = nullptr;
};
