#include "Server.hpp"

#include <QDebug>

Server::Server(QGuiApplication *app, int swapIntervalOption)
    : QObject(app)
    , m_localeSettingsService(this)
    , m_x11WindowManagerService(this)
    , m_frontendLoader(this, app, swapIntervalOption)
{
    // The session service (maia-session-service) ends the shell with SIGTERM: the frontend is
    // unloaded before the engine goes
    connect(app, &QCoreApplication::aboutToQuit, this, [this] { m_frontendLoader.uninit(); });
}

Server::~Server() = default;

bool Server::start()
{
    return m_frontendLoader.start();
}
