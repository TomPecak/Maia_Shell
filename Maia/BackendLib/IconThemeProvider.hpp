#ifndef ICONTHEMEPROVIDER_H
#define ICONTHEMEPROVIDER_H

// image://icontheme/<name>: an icon of the icon theme ("org.kde.kate", "folder") or an image file
// (an absolute path, as an Icon= of a desktop entry may be), at the requested size. Lumen's
// Theme.iconUrl().
//
// Loaded asynchronously, and never in the image reader's thread: QIcon (the theme lookup, the
// platform's icon engine that colours Breeze's SVGs) belongs to the GUI thread. The icons are
// rendered there one by one, at most a few milliseconds per turn of the event loop, so a list that
// asks for twenty icons at once never holds a frame back; every icon rendered is kept (by name and
// size), and asked again it comes at once.

#include <QtQuick/QQuickAsyncImageProvider>

#include <memory>

class IconRenderer;

class IconThemeProvider : public QQuickAsyncImageProvider
{
public:
    // In the GUI thread
    IconThemeProvider();
    ~IconThemeProvider() override;

    // In the image reader's thread
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requestedSize) override;

private:
    std::unique_ptr<IconRenderer> m_renderer;
};

#endif // ICONTHEMEPROVIDER_H
