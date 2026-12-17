#include "ScreenPlacement.h"

#include <LayerShellQt/Window>

#include <QDebug>
#include <QGuiApplication>

namespace MaiaDisplays {

ScreenPlacement::ScreenPlacement(QWindow *window)
    : QObject(window)
    , m_window(window)
{
    // The compositor takes the surface away when its screen goes: the window stays (shown, with
    // no surface) until it is placed again, instead of being closed for good
    LayerShellQt::Window::get(window)->setCloseOnDismissed(false);
    connect(window, &QWindow::visibleChanged, this, &ScreenPlacement::visibilityChanged);
    connect(window, &QWindow::screenChanged, this, &ScreenPlacement::windowScreenChanged);
    connect(qGuiApp, &QGuiApplication::screenRemoved, this, &ScreenPlacement::screenRemoved);
    if (window->isVisible())
        m_surfaceScreen = window->screen();
}

ScreenPlacement *ScreenPlacement::qmlAttachedProperties(QObject *object)
{
    auto *window = qobject_cast<QWindow *>(object);
    if (!window) {
        qWarning() << "[Maia.Displays] ScreenPlacement is for windows, not" << object;
        return nullptr;
    }
    return new ScreenPlacement(window);
}

void ScreenPlacement::setScreen(QScreen *screen)
{
    if (m_screen == screen)
        return;
    m_screen = screen;
    place();
    Q_EMIT screenChanged();
}

void ScreenPlacement::visibilityChanged(bool visible)
{
    if (m_moving)
        return;
    m_surfaceScreen = visible ? (m_screen ? m_screen.data() : m_window->screen()) : nullptr;
}

void ScreenPlacement::screenRemoved(QScreen *screen)
{
    if (screen != m_surfaceScreen)
        return;
    // The compositor takes the surface away; the window waits for a screen that exists
    m_surfaceScreen = nullptr;
    if (screen != m_screen)
        place();
}

void ScreenPlacement::place()
{
    if (!m_screen)
        return;
    if (!m_window->isVisible()) {
        // Taken when the window is shown
        LayerShellQt::Window::get(m_window)->setScreen(m_screen);
        m_window->setScreen(m_screen);
        return;
    }
    if (m_surfaceScreen == m_screen)
        return;
    // A new surface on the new screen
    m_moving = true;
    m_window->setVisible(false);
    LayerShellQt::Window::get(m_window)->setScreen(m_screen);
    m_window->setScreen(m_screen);
    m_window->setVisible(true);
    m_moving = false;
    m_surfaceScreen = m_screen;
    ++m_moves;
}

} // namespace MaiaDisplays
