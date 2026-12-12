#include "Explorer.h"

#include "BookmarkDrop.h"

#include <QClipboard>
#include <QDateTime>
#include <QDir>
#include <QGuiApplication>
#include <QIcon>
#include <QLocale>
#include <QMimeData>
#include <QPalette>
#include <QQmlEngine>
#include <QUrl>

namespace {

// The clipboard formats of KDE and GNOME for files that are cut, not copied
const QString KdeCut = QStringLiteral("application/x-kde-cutselection");
const QString GnomeFiles = QStringLiteral("x-special/gnome-copied-files");

QVariantMap mapOf(const QVariant &value)
{
    return value.toMap();
}

} // namespace

Explorer::Explorer(QObject *parent)
    : QObject(parent)
{
    if (auto *clipboard = QGuiApplication::clipboard()) {
        connect(clipboard, &QClipboard::dataChanged, this, &Explorer::readClipboard);
        readClipboard();
    }
}

Explorer *Explorer::create(QQmlEngine *, QJSEngine *)
{
    return new Explorer;
}

void Explorer::setFiles(MaiaFiles::Files *files)
{
    if (m_files == files)
        return;
    if (m_files)
        disconnect(m_files, nullptr, this, nullptr);
    m_files = files;
    if (!files) {
        bump();
        return;
    }
    auto update = [this] {
        m_placeIcons.clear();
        for (const QVariant &place : m_files->places()) {
            const QVariantMap map = mapOf(place);
            m_placeIcons.insert(map.value(QStringLiteral("path")).toString(), map.value(QStringLiteral("iconName")).toString());
        }
        bump();
    };
    connect(files, &MaiaFiles::Files::placesChanged, this, update);
    connect(files, &MaiaFiles::Files::drivesChanged, this, &Explorer::bump);
    connect(files, &MaiaFiles::Files::homePathChanged, this, &Explorer::bump);
    update();
}

void Explorer::bump()
{
    ++m_revision;
    Q_EMIT revisionChanged();
}

QStringList Explorer::quickAccess() const
{
    QStringList list;
    if (!m_files)
        return list;
    for (const QVariant &place : m_files->places()) {
        const QVariantMap map = mapOf(place);
        const QString path = map.value(QStringLiteral("path")).toString();
        // Hidden by the user (here or in Dolphin)
        if (path != m_files->homePath() && !map.value(QStringLiteral("hidden")).toBool())
            list.append(path);
    }
    return list;
}

// --- Locations ---

bool Explorer::isFolderPath(const QString &location) const
{
    return location.startsWith(QLatin1Char('/'));
}

bool Explorer::isTrash(const QString &location) const
{
    return location == trashLocation();
}

QString Explorer::displayName(const QString &location) const
{
    if (location == startPage())
        return tr("Home");
    if (location == computerPage())
        return tr("This PC");
    if (isTrash(location))
        return tr("Recycle Bin");
    if (location == QLatin1String("/"))
        return tr("File System");
    if (m_files) {
        for (const QVariant &drive : m_files->drives()) {
            const QVariantMap map = mapOf(drive);
            if (map.value(QStringLiteral("mountPoint")).toString() == location)
                return map.value(QStringLiteral("name")).toString();
        }
        // The XDG folders by their names in the user's language ("Dokumenty")
        for (const QVariant &place : m_files->places()) {
            const QVariantMap map = mapOf(place);
            if (map.value(QStringLiteral("path")).toString() == location && location != m_files->homePath())
                return map.value(QStringLiteral("name")).toString();
        }
    }
    const int slash = location.lastIndexOf(QLatin1Char('/'));
    return slash >= 0 ? location.mid(slash + 1) : location;
}

QString Explorer::parentLocation(const QString &location) const
{
    if (isTrash(location))
        return startPage();
    if (!isFolderPath(location))
        return {};
    if (location == QLatin1String("/"))
        return computerPage();
    const int slash = location.lastIndexOf(QLatin1Char('/'));
    return slash <= 0 ? QStringLiteral("/") : location.left(slash);
}

QVariantList Explorer::segments(const QString &location) const
{
    auto segment = [this](const QString &p) {
        return QVariantMap{{QStringLiteral("name"), displayName(p)}, {QStringLiteral("path"), p}};
    };
    if (!isFolderPath(location))
        return {segment(location)};

    // The longest known root: the home folder, a mount point, or "/"
    QString root = QStringLiteral("/");
    QStringList roots;
    if (m_files) {
        roots.append(m_files->homePath());
        for (const QVariant &drive : m_files->drives())
            roots.append(mapOf(drive).value(QStringLiteral("mountPoint")).toString());
    }
    for (const QString &candidate : std::as_const(roots)) {
        if (candidate.isEmpty() || candidate == QLatin1String("/"))
            continue;
        if ((location == candidate || location.startsWith(candidate + QLatin1Char('/'))) && candidate.size() > root.size())
            root = candidate;
    }
    QVariantList result;
    if (root == QLatin1String("/"))
        result.append(segment(computerPage()));
    result.append(segment(root));
    QString current = root;
    const QStringList rest = location.mid(root.size()).split(QLatin1Char('/'), Qt::SkipEmptyParts);
    for (const QString &part : rest) {
        if (!current.endsWith(QLatin1Char('/')))
            current += QLatin1Char('/');
        current += part;
        result.append(segment(current));
    }
    return result;
}

QString Explorer::toLocation(const QString &location) const
{
    return isFolderPath(location) ? location : displayName(location);
}

QString Explorer::fromLocation(const QString &text) const
{
    QString location = text.trimmed();
    const QString lower = location.toLower();
    if (lower == QLatin1String("home") || lower == tr("Home").toLower())
        return startPage();
    if (lower == QLatin1String("this pc") || lower == tr("This PC").toLower())
        return computerPage();
    if (lower == QLatin1String("trash:") || lower == QLatin1String("trash") || lower == QLatin1String("recycle bin")
        || lower == tr("Recycle Bin").toLower())
        return trashLocation();
    const QString home = m_files ? m_files->homePath() : QDir::homePath();
    if (location == QLatin1String("~"))
        return home;
    if (location.startsWith(QLatin1String("~/")))
        location = home + location.mid(1);
    if (location.startsWith(QLatin1String("file://")))
        location = QUrl(location).toLocalFile();
    if (!location.startsWith(QLatin1Char('/')))
        return {};
    return QDir::cleanPath(location);
}

QString Explorer::shortPath(const QString &path) const
{
    const QString home = m_files ? m_files->homePath() : QString();
    if (!home.isEmpty() && (path == home || path.startsWith(home + QLatin1Char('/'))))
        return QLatin1Char('~') + path.mid(home.size());
    return path;
}

// --- Words ---

QString Explorer::formatSize(double bytes) const
{
    if (bytes < 0)
        return {};
    if (bytes < 1024)
        return tr("%1 B").arg(qRound64(bytes));
    const QStringList units{tr("KB"), tr("MB"), tr("GB"), tr("TB")};
    double value = bytes / 1024;
    int unit = 0;
    while (value >= 1024 && unit < 3) {
        value /= 1024;
        ++unit;
    }
    const QLocale locale;
    return QStringLiteral("%1 %2").arg(value < 10 ? locale.toString(value, 'f', 1) : locale.toString(qRound64(value)), units.at(unit));
}

QString Explorer::formatDate(double ms) const
{
    if (ms <= 0)
        return {};
    return QLocale().toString(QDateTime::fromMSecsSinceEpoch(qint64(ms)), QLocale::ShortFormat);
}

QString Explorer::formatRelative(double ms) const
{
    if (ms <= 0)
        return {};
    const qint64 minutes = (QDateTime::currentMSecsSinceEpoch() - qint64(ms)) / 60000;
    if (minutes < 60)
        return minutes <= 1 ? tr("Just now") : tr("%1 minutes ago").arg(minutes);
    const qint64 hours = (minutes + 30) / 60;
    if (hours < 24)
        return hours == 1 ? tr("An hour ago") : tr("%1 hours ago").arg(hours);
    const qint64 days = (hours + 12) / 24;
    if (days < 7)
        return days == 1 ? tr("Yesterday") : tr("%1 days ago").arg(days);
    return formatDate(ms);
}

// --- Icons ---

// The application's palette by the window's theme: the KDE icon engine takes the text and accent
// colours of Breeze's icons from it, so the icons suit the background whatever the user's colour
// scheme (the prototype's rule)
void Explorer::setDarkIcons(bool dark)
{
    const QColor background = dark ? QColor(0x23, 0x23, 0x26) : QColor(0xfc, 0xfc, 0xfc);
    const QColor text = dark ? QColor(0xfc, 0xfc, 0xfc) : QColor(0x23, 0x26, 0x29);
    QPalette palette;
    palette.setColor(QPalette::Window, background);
    palette.setColor(QPalette::Base, background);
    palette.setColor(QPalette::WindowText, text);
    palette.setColor(QPalette::Text, text);
    palette.setColor(QPalette::ButtonText, text);
    palette.setColor(QPalette::Highlight, QColor(0x3d, 0xae, 0xe9));
    palette.setColor(QPalette::Accent, QColor(0x3d, 0xae, 0xe9));
    QGuiApplication::setPalette(palette);
    m_iconCache.clear();
    if (m_darkIcons == dark)
        return;
    m_darkIcons = dark;
    Q_EMIT darkIconsChanged();
}

QString Explorer::fileIcon(const QString &iconName, const QString &genericIconName, bool isDir) const
{
    const QString key = iconName + QLatin1Char('|') + genericIconName + (isDir ? QStringLiteral("|d") : QString());
    auto cached = m_iconCache.constFind(key);
    if (cached != m_iconCache.cend())
        return cached.value();
    QStringList candidates{iconName, genericIconName};
    if (isDir) {
        candidates.append(QStringLiteral("folder"));
    } else {
        candidates.append(QStringLiteral("text-x-generic"));
    }
    candidates.append(QStringLiteral("unknown"));
    QString result = candidates.constLast();
    for (const QString &candidate : std::as_const(candidates)) {
        if (!candidate.isEmpty() && QIcon::hasThemeIcon(candidate)) {
            result = candidate;
            break;
        }
    }
    m_iconCache.insert(key, result);
    return result;
}

QString Explorer::folderIcon(const QString &location) const
{
    if (location == startPage())
        return fileIcon(QStringLiteral("user-home"), {}, true);
    if (location == computerPage())
        return fileIcon(QStringLiteral("computer"), {}, true);
    if (isTrash(location))
        return fileIcon(QStringLiteral("user-trash"), {}, true);
    if (location == QLatin1String("/"))
        return fileIcon(QStringLiteral("drive-harddisk"), {}, true);
    if (m_files) {
        for (const QVariant &drive : m_files->drives()) {
            const QVariantMap map = mapOf(drive);
            if (map.value(QStringLiteral("mountPoint")).toString() == location)
                return fileIcon(map.value(QStringLiteral("removable")).toBool() ? QStringLiteral("drive-removable-media")
                                                                                 : QStringLiteral("drive-harddisk"),
                                {}, true);
        }
    }
    return fileIcon(m_placeIcons.value(location, QStringLiteral("folder")), {}, true);
}

// --- Clipboard ---

void Explorer::copyToClipboard(const QStringList &paths, bool cut)
{
    auto *data = new QMimeData;
    QList<QUrl> urls;
    QByteArray gnome = cut ? "cut" : "copy";
    for (const QString &path : paths) {
        const QUrl url = QUrl::fromLocalFile(path);
        urls.append(url);
        gnome += '\n' + url.toEncoded();
    }
    data->setUrls(urls);
    data->setData(GnomeFiles, gnome);
    if (cut)
        data->setData(KdeCut, "1");
    // Text editors get the paths
    data->setText(paths.join(QLatin1Char('\n')));
    QGuiApplication::clipboard()->setMimeData(data);
}

void Explorer::clearClipboard()
{
    QGuiApplication::clipboard()->clear();
}

void Explorer::readClipboard()
{
    const QMimeData *data = QGuiApplication::clipboard()->mimeData();
    QStringList paths;
    bool cut = false;
    if (data && data->hasUrls()) {
        for (const QUrl &url : data->urls()) {
            if (url.isLocalFile())
                paths.append(url.toLocalFile());
        }
        cut = data->data(KdeCut) == "1" || data->data(GnomeFiles).startsWith("cut");
    }
    if (paths == m_clipboardPaths && cut == m_clipboardCut)
        return;
    m_clipboardPaths = paths;
    m_clipboardCut = cut;
    Q_EMIT clipboardChanged();
}

void Explorer::dropOnBookmarks(const QStringList &paths, const QString &before, const QJSValue &callback)
{
    if (!m_files)
        return;
    // In the order of the drag: each one lands before `before`, after the ones before it
    for (const BookmarkDrop::Step &step : BookmarkDrop::plan(paths, m_files->bookmarks(), before)) {
        if (step.kind == BookmarkDrop::Step::Add)
            m_files->addBookmark(step.path, {}, before, callback);
        else
            m_files->moveBookmark(step.id, before, callback);
    }
}

QStringList Explorer::pinnable(const QStringList &paths) const
{
    return m_files ? BookmarkDrop::pinnable(paths, m_files->places()) : paths;
}

QStringList Explorer::localPaths(const QList<QUrl> &urls) const
{
    return BookmarkDrop::localPaths(urls);
}

QString Explorer::uriList(const QStringList &paths) const
{
    return QString::fromLatin1(BookmarkDrop::uriList(paths));
}
