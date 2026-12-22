#pragma once

// FrontendLoader: the frontend of this shell process, for its whole life. The session service
// (maia-session-service) chooses it and starts the shell with it in the environment:
//
//   MAIA_FRONTEND        its id ("org.maia.lumen")
//   MAIA_FRONTEND_ENTRY  the QML file of its shell
//
// A switch to another frontend is the session service starting another shell process: nothing of
// a frontend is ever unloaded here but at the end. Once the frontend is on screen, the session
// service is told (FirstFrameReporter).

#include <QObject>

#include "../FirstFrameReporter.hpp"
#include "QmlGui.hpp"

class FrontendLoader : public QObject
{
    Q_OBJECT
public:
    explicit FrontendLoader(QObject *parent = nullptr, QGuiApplication *app = nullptr, int swapIntervalOption = 0);
    ~FrontendLoader() override;

    // false: no frontend to load (no MAIA_FRONTEND_ENTRY), or it did not load
    bool start();

    void uninit();

private:
    QmlGui m_qmlGui;
    FirstFrameReporter m_firstFrame;
};
