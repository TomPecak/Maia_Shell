#include "FileData.h"

namespace MaiaFiles {

QString joinPath(const QString &folder, const QString &name)
{
    if (folder.isEmpty())
        return name;
    if (folder.endsWith(QLatin1Char('/')))
        return folder + name;
    return folder + QLatin1Char('/') + name;
}

QString FileEntry::path() const
{
    return trashId.isEmpty() ? joinPath(location, name) : trashFile;
}

QVariantMap FileEntry::toMap() const
{
    QVariantMap map{
        {QStringLiteral("name"), name},
        {QStringLiteral("path"), path()},
        {QStringLiteral("location"), location},
        {QStringLiteral("isDir"), isDir},
        {QStringLiteral("isSymlink"), isSymlink},
        {QStringLiteral("isHidden"), isHidden},
        {QStringLiteral("size"), double(size)},
        {QStringLiteral("modified"), double(modified)},
        {QStringLiteral("mimeType"), mimeType},
        {QStringLiteral("typeName"), typeName},
        {QStringLiteral("iconName"), iconName},
        {QStringLiteral("genericIconName"), genericIconName},
        {QStringLiteral("canWrite"), canWrite},
        {QStringLiteral("isExecutable"), isExecutable},
        {QStringLiteral("symlinkTarget"), symlinkTarget},
    };
    if (!trashId.isEmpty()) {
        map.insert(QStringLiteral("trashId"), trashId);
        map.insert(QStringLiteral("originalPath"), originalPath);
        map.insert(QStringLiteral("deleted"), double(deleted));
    }
    return map;
}

QVariantMap PlaceData::toMap() const
{
    return {
        {QStringLiteral("name"), name},
        {QStringLiteral("path"), path},
        {QStringLiteral("iconName"), iconName},
        {QStringLiteral("kind"), kind},
        {QStringLiteral("hidden"), hidden},
    };
}

QVariantMap BookmarkData::toMap() const
{
    return {
        {QStringLiteral("id"), id},
        {QStringLiteral("name"), name},
        {QStringLiteral("uri"), uri},
        {QStringLiteral("path"), path},
        {QStringLiteral("iconName"), iconName},
    };
}

QVariantMap DriveData::toMap() const
{
    return {
        {QStringLiteral("name"), name},
        {QStringLiteral("mountPoint"), mountPoint},
        {QStringLiteral("device"), device},
        {QStringLiteral("fsType"), fsType},
        {QStringLiteral("total"), double(total)},
        {QStringLiteral("free"), double(free)},
        {QStringLiteral("removable"), removable},
        {QStringLiteral("isRoot"), isRoot},
    };
}

} // namespace MaiaFiles
