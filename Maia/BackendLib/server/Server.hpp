#pragma once

// The shell process (appMaiaServer --mode server): one frontend for its whole life (FrontendLoader),
// and the D-Bus services the frontends still use (the locale's settings, KWin's reconfiguration
// for XPLuna).

#include <QGuiApplication>
#include <QObject>

#include "FrontendLoader.hpp"
#include "LocaleSettingsService.hpp"
#include "X11WindowManagerService.hpp"

class Server : public QObject
{
    Q_OBJECT
public:
    explicit Server(QGuiApplication *app = nullptr, int swapInterval = 0);
    ~Server() override;

    // false: there is no frontend to show
    bool start();

private:
    LocaleSettingsService m_localeSettingsService;
    WindowManagerX11Service m_x11WindowManagerService;
    FrontendLoader m_frontendLoader;
};
