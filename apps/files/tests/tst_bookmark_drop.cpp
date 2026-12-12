// What a drop on the Bookmarks does (BookmarkDrop): which folders are added, which bookmarks move,
// in which order; the URLs of a drop from another program.

#include <QTest>
#include <QVariantMap>

#include "BookmarkDrop.h"

using BookmarkDrop::Step;

namespace
{
QVariantMap bookmark(const QString &id, const QString &path)
{
    return {{QStringLiteral("id"), id}, {QStringLiteral("path"), path}, {QStringLiteral("name"), path.section(QLatin1Char('/'), -1)}};
}

// a /work, b /music, c /photos
const QVariantList bookmarks{bookmark(QStringLiteral("a"), QStringLiteral("/work")), bookmark(QStringLiteral("b"), QStringLiteral("/music")),
                             bookmark(QStringLiteral("c"), QStringLiteral("/photos"))};

Step add(const QString &path)
{
    return {Step::Add, path, {}};
}

Step move(const QString &id)
{
    return {Step::Move, {}, id};
}
} // namespace

class TestBookmarkDrop : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void aNewFolder_isAdded()
    {
        QCOMPARE(BookmarkDrop::plan({QStringLiteral("/home/u/Projects")}, bookmarks, QStringLiteral("b")),
                 QList<Step>{add(QStringLiteral("/home/u/Projects"))});
        QCOMPARE(BookmarkDrop::plan({QStringLiteral("/home/u/Projects")}, {}, QString()), QList<Step>{add(QStringLiteral("/home/u/Projects"))});
    }

    void severalFolders_keepTheirOrder_eachOnce()
    {
        QCOMPARE(BookmarkDrop::plan({QStringLiteral("/x"), QStringLiteral("/y"), QStringLiteral("/x/"), QStringLiteral("/z")}, bookmarks, QString()),
                 (QList<Step>{add(QStringLiteral("/x")), add(QStringLiteral("/y")), add(QStringLiteral("/z"))}));
    }

    void aBookmarkedFolder_movesInsteadOfASecondBookmark()
    {
        // /photos (c) dropped before /work (a)
        QCOMPARE(BookmarkDrop::plan({QStringLiteral("/photos")}, bookmarks, QStringLiteral("a")), QList<Step>{move(QStringLiteral("c"))});
        // A path written another way is the same folder
        QCOMPARE(BookmarkDrop::plan({QStringLiteral("/photos/")}, bookmarks, QStringLiteral("a")), QList<Step>{move(QStringLiteral("c"))});
        // To the end
        QCOMPARE(BookmarkDrop::plan({QStringLiteral("/work")}, bookmarks, QString()), QList<Step>{move(QStringLiteral("a"))});
    }

    void aBookmarkDroppedWhereItIs_staysAsItIs()
    {
        // b before itself, or before its next one (c): the same place
        QCOMPARE(BookmarkDrop::plan({QStringLiteral("/music")}, bookmarks, QStringLiteral("b")), QList<Step>{});
        QCOMPARE(BookmarkDrop::plan({QStringLiteral("/music")}, bookmarks, QStringLiteral("c")), QList<Step>{});
        // The last one at the end
        QCOMPARE(BookmarkDrop::plan({QStringLiteral("/photos")}, bookmarks, QString()), QList<Step>{});
        // Moved one place down: before the one after its next
        QCOMPARE(BookmarkDrop::plan({QStringLiteral("/work")}, bookmarks, QStringLiteral("c")), QList<Step>{move(QStringLiteral("a"))});
    }

    void aMixedDrop_addsAndMoves_inTheDraggedOrder()
    {
        QCOMPARE(BookmarkDrop::plan({QStringLiteral("/new"), QStringLiteral("/photos"), QStringLiteral("/other")}, bookmarks, QStringLiteral("a")),
                 (QList<Step>{add(QStringLiteral("/new")), move(QStringLiteral("c")), add(QStringLiteral("/other"))}));
        // The landing bookmark itself among the dragged ones stays, the others go before it
        QCOMPARE(BookmarkDrop::plan({QStringLiteral("/work"), QStringLiteral("/photos")}, bookmarks, QStringLiteral("a")),
                 QList<Step>{move(QStringLiteral("c"))});
    }

    void anUnknownLandingBookmark_isLeftToTheService()
    {
        // Gone meanwhile (Dolphin removed it): the service puts it at the end
        QCOMPARE(BookmarkDrop::plan({QStringLiteral("/x")}, bookmarks, QStringLiteral("gone")), QList<Step>{add(QStringLiteral("/x"))});
        QCOMPARE(BookmarkDrop::plan({QStringLiteral("/work")}, bookmarks, QStringLiteral("gone")), QList<Step>{move(QStringLiteral("a"))});
    }

    void nothing_isNothing()
    {
        QCOMPARE(BookmarkDrop::plan({}, bookmarks, QString()), QList<Step>{});
        QCOMPARE(BookmarkDrop::plan({QString()}, bookmarks, QString()), QList<Step>{});
    }

    void theStandardPlacesShown_needNoBookmark()
    {
        const QVariantList places{QVariantMap{{QStringLiteral("path"), QStringLiteral("/home/u")}, {QStringLiteral("hidden"), false}},
                                  QVariantMap{{QStringLiteral("path"), QStringLiteral("/home/u/Documents")}, {QStringLiteral("hidden"), false}},
                                  QVariantMap{{QStringLiteral("path"), QStringLiteral("/home/u/Music")}, {QStringLiteral("hidden"), true}}};
        // Shown in Places already: nothing to do; a hidden one is shown again; any other folder
        QCOMPARE(BookmarkDrop::pinnable({QStringLiteral("/home/u/Documents/"), QStringLiteral("/home/u")}, places), QStringList{});
        QCOMPARE(BookmarkDrop::pinnable({QStringLiteral("/home/u/Documents"), QStringLiteral("/home/u/Music"), QStringLiteral("/home/u/Projects")}, places),
                 (QStringList{QStringLiteral("/home/u/Music"), QStringLiteral("/home/u/Projects")}));
        QCOMPARE(BookmarkDrop::pinnable({QStringLiteral("/mnt/data")}, {}), QStringList{QStringLiteral("/mnt/data")});
    }

    void droppedUrls_localFilesOnly()
    {
        QCOMPARE(BookmarkDrop::localPaths({QUrl(QStringLiteral("file:///home/u/My%20Files")), QUrl(QStringLiteral("file:///tmp/"))}),
                 (QStringList{QStringLiteral("/home/u/My Files"), QStringLiteral("/tmp")}));
        // One remote place: none of them (a drop is all or nothing)
        QCOMPARE(BookmarkDrop::localPaths({QUrl(QStringLiteral("file:///tmp")), QUrl(QStringLiteral("https://example.org/"))}), QStringList{});
        QCOMPARE(BookmarkDrop::localPaths({QUrl(QStringLiteral("sftp://host/home"))}), QStringList{});
        QCOMPARE(BookmarkDrop::localPaths({}), QStringList{});
    }

    void theUriList_roundTrips()
    {
        const QStringList paths{QStringLiteral("/home/u/My Files"), QStringLiteral("/home/u/żółw")};
        const QByteArray list = BookmarkDrop::uriList(paths);
        QVERIFY(list.endsWith("\r\n"));
        QList<QUrl> urls;
        for (const QByteArray &line : list.split('\n')) {
            if (!line.trimmed().isEmpty())
                urls.append(QUrl::fromEncoded(line.trimmed()));
        }
        QCOMPARE(BookmarkDrop::localPaths(urls), paths);
    }
};

QTEST_GUILESS_MAIN(TestBookmarkDrop)
#include "tst_bookmark_drop.moc"
