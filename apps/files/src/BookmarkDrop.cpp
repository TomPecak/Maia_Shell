#include "BookmarkDrop.h"

#include <QDir>
#include <QVariantMap>

namespace BookmarkDrop
{
namespace
{
QString normalized(const QString &path)
{
    return path.isEmpty() ? path : QDir::cleanPath(path);
}
} // namespace

QList<Step> plan(const QStringList &paths, const QVariantList &bookmarks, const QString &before)
{
    // The bookmarks in their order, by path
    QStringList bookmarkPaths;
    QStringList bookmarkIds;
    for (const QVariant &bookmark : bookmarks) {
        const QVariantMap map = bookmark.toMap();
        bookmarkPaths.append(normalized(map.value(QStringLiteral("path")).toString()));
        bookmarkIds.append(map.value(QStringLiteral("id")).toString());
    }
    // The bookmark right before the landing place: a single bookmark dropped between itself and
    // its neighbour stays
    const int beforeIndex = before.isEmpty() ? bookmarkIds.size() : bookmarkIds.indexOf(before);

    QList<Step> steps;
    QStringList seen;
    for (const QString &dropped : paths) {
        const QString path = normalized(dropped);
        if (path.isEmpty() || seen.contains(path))
            continue;
        seen.append(path);
        const int index = bookmarkPaths.indexOf(path);
        if (index < 0) {
            steps.append({Step::Add, path, {}});
            continue;
        }
        const QString &id = bookmarkIds.at(index);
        const bool inPlace = paths.size() == 1 && beforeIndex >= 0 && (index == beforeIndex || index + 1 == beforeIndex);
        if (id == before || inPlace)
            continue;
        steps.append({Step::Move, {}, id});
    }
    return steps;
}

QStringList pinnable(const QStringList &paths, const QVariantList &places)
{
    QStringList shown;
    for (const QVariant &place : places) {
        const QVariantMap map = place.toMap();
        if (!map.value(QStringLiteral("hidden")).toBool())
            shown.append(normalized(map.value(QStringLiteral("path")).toString()));
    }
    QStringList result;
    for (const QString &path : paths) {
        if (!path.isEmpty() && !shown.contains(normalized(path)))
            result.append(path);
    }
    return result;
}

QStringList localPaths(const QList<QUrl> &urls)
{
    QStringList paths;
    for (const QUrl &url : urls) {
        if (!url.isLocalFile())
            return {};
        paths.append(normalized(url.toLocalFile()));
    }
    return paths;
}

QByteArray uriList(const QStringList &paths)
{
    QByteArray list;
    for (const QString &path : paths)
        list += QUrl::fromLocalFile(path).toEncoded() + "\r\n";
    return list;
}
} // namespace BookmarkDrop
