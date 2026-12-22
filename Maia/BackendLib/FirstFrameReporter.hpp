#pragma once

// FirstFrameReporter: tells the session service that this shell's frontend is on screen
// (Maia.Frontends: reportShown), once every visible window of an engine's root
// objects has drawn its first frame. The frontend is the process's MAIA_FRONTEND, set by the session
// service for the shell it starts (and inherited by the shell's client processes). Without one (a
// shell started by hand) it says nothing.
//
// A frontend whose root has no window of its own (the Maia frontend: its windows are client
// processes of the shell) is reported by the client processes that show a window.

#include <QObject>
#include <QSet>

class QQmlApplicationEngine;
class QQuickWindow;

class FirstFrameReporter : public QObject
{
    Q_OBJECT

public:
    explicit FirstFrameReporter(QObject *parent = nullptr);

    // The visible root windows of `engine`, once all of them have drawn a frame
    void watch(QQmlApplicationEngine &engine);

private:
    void framed(QQuickWindow *window);

    QString m_frontend;
    QSet<QQuickWindow *> m_waiting;
    bool m_reported = false;
};
