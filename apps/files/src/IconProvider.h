#pragma once

// Colourful icons of the icon theme (image://icon/<name>), as in the TestIPCFileManager prototype.
//
// Plasma 6's Breeze icons have "currentColor" and ColorScheme-* classes in their SVGs; the
// platform's icon engine (KIconEngine, behind QIcon::fromTheme) colours them from the
// application's palette. Qt Quick's IconImage reads the SVG past that engine, so folders come out
// black - hence this provider. The palette follows Lumen's light / dark (Explorer.darkIcons).

#include <QIcon>
#include <QQuickImageProvider>

class IconProvider : public QQuickImageProvider
{
public:
    IconProvider()
        : QQuickImageProvider(QQuickImageProvider::Pixmap)
    {
    }

    QPixmap requestPixmap(const QString &id, QSize *size, const QSize &requestedSize) override
    {
        // requestedSize is in device pixels already (sourceSize * devicePixelRatio)
        const QSize pixels = requestedSize.isValid() ? requestedSize : QSize(64, 64);
        // "name?dark" / "name?light": the variant is in the address, so that after a change of
        // the theme the icons are loaded again (with the new palette), not from the cache
        const QString name = id.section(QLatin1Char('?'), 0, 0);
        // An application's Icon= may be a file instead of a name of the theme
        QIcon icon = name.startsWith(QLatin1Char('/')) ? QIcon(name) : QIcon::fromTheme(name);
        if (icon.isNull())
            icon = QIcon::fromTheme(QStringLiteral("unknown"));
        QPixmap pixmap = icon.pixmap(pixels, 1.0);
        if (pixmap.isNull()) {
            // No icon theme (no graphical session): an empty icon instead of an error in the log
            pixmap = QPixmap(pixels);
            pixmap.fill(Qt::transparent);
        }
        if (size)
            *size = pixmap.size();
        return pixmap;
    }
};
