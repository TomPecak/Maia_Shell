#pragma once

// ScreenPlacement: keeps a shell's layer-shell window on a screen (an attached type of Maia.Displays).
//
//   Window {
//       ScreenPlacement.screen: Displays.primaryScreen
//       LayerShell.Window.layer: …
//   }
//
// A layer-shell surface gets its output once, when it is created (layer-shell-qt reads the screen
// then and never again). So when `screen` changes while the window is shown, the window is hidden
// and shown again: a new surface on the new screen, the QML items and their state stay. The same
// when the compositor takes the surface away because its screen went (a monitor unplugged): the
// window is not closed then (layer-shell-qt would close it), and it comes back on `screen` as soon
// as that is a screen that exists. A null `screen` leaves the window where it is.
//
// Only for layer-shell windows (it makes the window one: LayerShellQt::Window::get).

#include <QObject>
#include <QPointer>
#include <QScreen>
#include <QWindow>
#include <QtQml/qqmlregistration.h>

namespace MaiaDisplays {

class ScreenPlacement : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("ScreenPlacement is an attached property of a Window")
    QML_ATTACHED(ScreenPlacement)

    // The screen for the window (null: wherever it is)
    Q_PROPERTY(QScreen *screen READ screen WRITE setScreen NOTIFY screenChanged)
    // The screen the window is on now (QWindow::screen; in QML a Window's `screen` is only a
    // description of it), e.g. for ScreensModel.except before the primary screen is known
    Q_PROPERTY(QScreen *windowScreen READ windowScreen NOTIFY windowScreenChanged)

public:
    explicit ScreenPlacement(QWindow *window);
    static ScreenPlacement *qmlAttachedProperties(QObject *object);

    QScreen *screen() const { return m_screen; }
    void setScreen(QScreen *screen);
    QScreen *windowScreen() const { return m_window->screen(); }

    // The screen the window's surface is on now (null: hidden, or its screen went)
    QScreen *surfaceScreen() const { return m_surfaceScreen; }
    // Surfaces made again so far (tests)
    int moves() const { return m_moves; }

Q_SIGNALS:
    void screenChanged();
    void windowScreenChanged();

private:
    void visibilityChanged(bool visible);
    void screenRemoved(QScreen *screen);
    // The window to `screen`: told before it is shown, or made again when shown elsewhere
    void place();

    QWindow *m_window;
    QPointer<QScreen> m_screen;
    QPointer<QScreen> m_surfaceScreen;
    bool m_moving = false;
    int m_moves = 0;
};

} // namespace MaiaDisplays
