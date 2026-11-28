// Maia.Files against the real files service, started with a home of its own (its folders, its
// trash, its XDG folders) in a temporary directory.

// Plain string literals in the expectations
#undef QT_NO_CAST_FROM_ASCII

#include "FileJob.h"
#include "Files.h"
#include "FilesConnection.h"
#include "FolderModel.h"

#include <QAbstractItemModelTester>
#include <QDir>
#include <QFile>
#include <QProcess>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <memory>

using namespace MaiaFiles;

namespace {

void write(const QString &path, const QByteArray &content = {})
{
    QDir().mkpath(QFileInfo(path).path());
    QFile file(path);
    QVERIFY(file.open(QIODevice::WriteOnly));
    file.write(content);
}

QStringList names(const FolderModel &model)
{
    QStringList list;
    for (int row = 0; row < model.rowCount(); ++row)
        list.append(model.data(model.index(row), FolderModel::NameRole).toString());
    return list;
}

QStringList selectedNames(const FolderModel &model)
{
    QStringList list;
    for (int row = 0; row < model.rowCount(); ++row) {
        if (model.data(model.index(row), FolderModel::SelectedRole).toBool())
            list.append(model.data(model.index(row), FolderModel::NameRole).toString());
    }
    return list;
}

} // namespace

class TestFiles : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase();
    void cleanupTestCase();
    void init();

    void aFolderSortedAndFiltered();
    void liveChanges();
    void selection();
    void aNewFolderIsSelectedWhenItComes();
    void renameAndErrors();
    void copyWithAQuestion();
    void cancelAtTheQuestion();
    void searchBelowAFolder();
    void theTrashAsAFolder();
    void aFolderThatIsNotThere();
    void bookmarksLive();
    void aRestartOfTheService();

private:
    void startService();
    void stopService();
    QString home(const QString &relative = {}) const
    {
        return relative.isEmpty() ? m_home : m_home + QLatin1Char('/') + relative;
    }

    std::unique_ptr<QTemporaryDir> m_root;
    QString m_home;
    QString m_socket;
    std::unique_ptr<QProcess> m_service;
};

void TestFiles::initTestCase()
{
    m_root = std::make_unique<QTemporaryDir>();
    QVERIFY(m_root->isValid());
    m_home = m_root->path() + QStringLiteral("/home");
    QDir().mkpath(home(QStringLiteral(".local/share")));
    QDir().mkpath(home(QStringLiteral(".config")));
    // The socket path stays short (108 bytes): the runtime directory, not the temporary one
    QString runtime = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (runtime.isEmpty())
        runtime = QStringLiteral("/tmp");
    m_socket = runtime + QStringLiteral("/mft-%1.sock").arg(QCoreApplication::applicationPid());
    // Before the connection exists: it reads its socket once
    qputenv("MAIA_FILES_SOCKET", m_socket.toUtf8());
    startService();
    QTRY_VERIFY_WITH_TIMEOUT(FilesConnection::instance()->isConnected(), 5000);
}

void TestFiles::cleanupTestCase()
{
    stopService();
    QFile::remove(m_socket);
}

void TestFiles::startService()
{
    m_service = std::make_unique<QProcess>();
    // Nothing of a Maia session around the test (MAIA_LOG_FILE would truncate the user's log)
    QProcessEnvironment environment;
    environment.insert(QStringLiteral("PATH"), QStringLiteral("/usr/bin:/bin"));
    environment.insert(QStringLiteral("HOME"), m_home);
    environment.insert(QStringLiteral("XDG_DATA_HOME"), home(QStringLiteral(".local/share")));
    environment.insert(QStringLiteral("XDG_CONFIG_HOME"), home(QStringLiteral(".config")));
    environment.insert(QStringLiteral("XDG_DATA_DIRS"), QStringLiteral("/usr/share"));
    environment.insert(QStringLiteral("LANG"), QStringLiteral("C.UTF-8"));
    environment.insert(QStringLiteral("MAIA_FILES_SOCKET"), m_socket);
    m_service->setProcessEnvironment(environment);
    m_service->setProcessChannelMode(QProcess::ForwardedErrorChannel);
    m_service->start(QStringLiteral(MAIA_FILES_SERVICE), {});
    QVERIFY(m_service->waitForStarted());
}

void TestFiles::stopService()
{
    if (!m_service)
        return;
    // Our own child, by its handle
    m_service->terminate();
    if (!m_service->waitForFinished(3000)) {
        m_service->kill();
        m_service->waitForFinished();
    }
    m_service.reset();
}

void TestFiles::init()
{
    QDir(home(QStringLiteral("work"))).removeRecursively();
    QDir().mkpath(home(QStringLiteral("work")));
}

void TestFiles::aFolderSortedAndFiltered()
{
    write(home(QStringLiteral("work/file10.txt")), "1234567890");
    write(home(QStringLiteral("work/file2.txt")), "12");
    write(home(QStringLiteral("work/File1.txt")), "1");
    write(home(QStringLiteral("work/.hidden")));
    QDir().mkpath(home(QStringLiteral("work/zfolder")));
    QDir().mkpath(home(QStringLiteral("work/afolder")));

    FolderModel model;
    QAbstractItemModelTester tester(&model, QAbstractItemModelTester::FailureReportingMode::QtTest);
    model.setPath(home(QStringLiteral("work")));
    QVERIFY(model.loading());
    QTRY_VERIFY(!model.loading());
    QCOMPARE(model.contentPath(), home(QStringLiteral("work")));
    // Folders first, names naturally; hidden ones left out
    QCOMPARE(names(model), (QStringList{"afolder", "zfolder", "File1.txt", "file2.txt", "file10.txt"}));
    QCOMPARE(model.hiddenCount(), 1);
    const QVariantMap first = model.get(2);
    QCOMPARE(first.value("path").toString(), home(QStringLiteral("work/File1.txt")));
    QCOMPARE(first.value("mimeType").toString(), QStringLiteral("text/plain"));
    QCOMPARE(first.value("canWrite").toBool(), true);

    model.setShowHidden(true);
    QCOMPARE(model.count(), 6);
    QCOMPARE(model.hiddenCount(), 0);
    model.setShowHidden(false);

    model.setSortRole(FolderModel::Size);
    model.setSortAscending(false);
    // Descending: ties (the folders' size) in the other order too
    QCOMPARE(names(model), (QStringList{"zfolder", "afolder", "file10.txt", "file2.txt", "File1.txt"}));
    model.setFoldersFirst(false);
    QCOMPARE(names(model).first(), QStringLiteral("file10.txt"));
    model.setFoldersFirst(true);
    model.setSortRole(FolderModel::Name);
    model.setSortAscending(true);

    model.setNameFilter(QStringLiteral("FILE"));
    QCOMPARE(names(model), (QStringList{"File1.txt", "file2.txt", "file10.txt"}));
    model.setNameFilter({});
    QCOMPARE(model.count(), 5);
}

void TestFiles::liveChanges()
{
    write(home(QStringLiteral("work/a.txt")), "a");
    FolderModel model;
    QAbstractItemModelTester tester(&model, QAbstractItemModelTester::FailureReportingMode::QtTest);
    model.setPath(home(QStringLiteral("work")));
    QTRY_VERIFY(!model.loading());
    QCOMPARE(names(model), QStringList{"a.txt"});

    QSignalSpy added(&model, &FolderModel::entriesAdded);
    write(home(QStringLiteral("work/b.txt")), "b");
    QTRY_COMPARE(names(model), (QStringList{"a.txt", "b.txt"}));
    QTRY_VERIFY(!added.isEmpty());
    QCOMPARE(added.first().first().toStringList(), QStringList{home(QStringLiteral("work/b.txt"))});

    // A change of size moves the row when sorted by size
    model.setSortRole(FolderModel::Size);
    write(home(QStringLiteral("work/a.txt")), "a much longer content");
    QTRY_COMPARE(names(model), (QStringList{"b.txt", "a.txt"}));
    QCOMPARE(model.get(1).value("size").toDouble(), 21.0);

    QFile::rename(home(QStringLiteral("work/b.txt")), home(QStringLiteral("work/c.txt")));
    QTRY_COMPARE(names(model), (QStringList{"c.txt", "a.txt"}));
    QFile::remove(home(QStringLiteral("work/a.txt")));
    QTRY_COMPARE(names(model), QStringList{"c.txt"});

    // Many at once: one sort, every entry there
    for (int i = 0; i < 200; ++i)
        write(home(QStringLiteral("work/many-%1").arg(i)));
    QTRY_COMPARE(model.count(), 201);
}

void TestFiles::selection()
{
    for (const char *name : {"1.txt", "2.txt", "3.txt", "4.txt", "5.txt"})
        write(home(QStringLiteral("work/") + QLatin1String(name)), name);
    FolderModel model;
    model.setPath(home(QStringLiteral("work")));
    QTRY_VERIFY(!model.loading());
    QSignalSpy changed(&model, &FolderModel::selectionChanged);

    model.select(1);
    QCOMPARE(selectedNames(model), QStringList{"2.txt"});
    QCOMPARE(model.anchorRow(), 1);
    model.select(3, FolderModel::Extend);
    QCOMPARE(selectedNames(model), (QStringList{"2.txt", "3.txt", "4.txt"}));
    model.select(0, FolderModel::Toggle);
    QCOMPARE(model.selectedCount(), 4);
    model.select(0, FolderModel::Extend); // from the new anchor, 0
    QCOMPARE(selectedNames(model), QStringList{"1.txt"});
    model.selectRange(4, 3, true);
    QCOMPARE(selectedNames(model), (QStringList{"1.txt", "4.txt", "5.txt"}));
    QCOMPARE(model.selectedSize(), 15.0);
    QCOMPARE(model.selectedPaths(), (QStringList{home("work/1.txt"), home("work/4.txt"), home("work/5.txt")}));
    QVERIFY(!changed.isEmpty());

    // By key: the selection survives another order
    model.setSortAscending(false);
    QCOMPARE(selectedNames(model), (QStringList{"5.txt", "4.txt", "1.txt"}));
    model.setSortAscending(true);

    // An entry that goes leaves it
    QFile::remove(home(QStringLiteral("work/4.txt")));
    QTRY_COMPARE(model.selectedCount(), 2);

    model.invertSelection();
    QCOMPARE(selectedNames(model), (QStringList{"2.txt", "3.txt"}));
    model.selectAll();
    QCOMPARE(model.selectedCount(), 4);
    // A filter keeps only what it shows
    model.setNameFilter(QStringLiteral("3"));
    QCOMPARE(model.selectedCount(), 1);
    model.setNameFilter({});
    model.clearSelection();
    QCOMPARE(model.selectedCount(), 0);
    QCOMPARE(model.anchorRow(), -1);

    // Another folder: nothing selected
    model.select(0);
    QDir().mkpath(home(QStringLiteral("work/sub")));
    QTRY_COMPARE(model.count(), 5);
    model.setPath(home(QStringLiteral("work/sub")));
    QTRY_COMPARE(model.contentPath(), home(QStringLiteral("work/sub")));
    QCOMPARE(model.selectedCount(), 0);
}

void TestFiles::aNewFolderIsSelectedWhenItComes()
{
    FolderModel model;
    model.setPath(home(QStringLiteral("work")));
    QTRY_VERIFY(!model.loading());

    QString created;
    QString error = QStringLiteral("none yet");
    FilesConnection::instance()->createFolder(home(QStringLiteral("work")), QStringLiteral("New folder"), this,
                                              [&](const QString &name, const QString &e) {
                                                  created = name;
                                                  error = e;
                                              });
    QTRY_COMPARE(error, QString());
    QCOMPARE(created, QStringLiteral("New folder"));
    // Asked for before the folder's change came: selected when it comes
    model.selectPaths({home(QStringLiteral("work/New folder"))});
    QTRY_COMPARE(selectedNames(model), QStringList{"New folder"});

    error = QStringLiteral("none yet");
    FilesConnection::instance()->createFolder(home(QStringLiteral("work")), QStringLiteral("New folder"), this,
                                              [&](const QString &name, const QString &e) {
                                                  created = name;
                                                  error = e;
                                              });
    QTRY_COMPARE(error, QString());
    QCOMPARE(created, QStringLiteral("New folder (2)"));
}

void TestFiles::renameAndErrors()
{
    write(home(QStringLiteral("work/a.txt")));
    write(home(QStringLiteral("work/b.txt")));
    QString error = QStringLiteral("none yet");
    auto done = [&](const QString &e) { error = e; };
    FilesConnection::instance()->rename(home(QStringLiteral("work")), QStringLiteral("a.txt"), QStringLiteral("b.txt"), this, done);
    QTRY_VERIFY(error != QStringLiteral("none yet"));
    QVERIFY2(error.contains(QStringLiteral("already")), qPrintable(error));

    error = QStringLiteral("none yet");
    FilesConnection::instance()->rename(home(QStringLiteral("work")), QStringLiteral("a.txt"), QStringLiteral("c.txt"), this, done);
    QTRY_COMPARE(error, QString());
    QVERIFY(QFile::exists(home(QStringLiteral("work/c.txt"))));

    FileEntry found;
    error = QStringLiteral("none yet");
    FilesConnection::instance()->stat(home(QStringLiteral("work/c.txt")), this, [&](const FileEntry &entry, const QString &e) {
        found = entry;
        error = e;
    });
    QTRY_COMPARE(error, QString());
    QCOMPARE(found.name, QStringLiteral("c.txt"));
}

void TestFiles::copyWithAQuestion()
{
    write(home(QStringLiteral("work/from/a.txt")), "new");
    write(home(QStringLiteral("work/from/b.txt")), "b");
    write(home(QStringLiteral("work/to/a.txt")), "old");
    Files files;
    QSignalSpy jobsChanged(&files, &Files::jobsChanged);
    FileJob *job = files.copy({home("work/from/a.txt"), home("work/from/b.txt")}, home(QStringLiteral("work/to")));
    QCOMPARE(files.jobs().size(), 1);
    QVERIFY(job->running());

    QTRY_VERIFY(job->conflictPending());
    QCOMPARE(job->conflictSource().value("name").toString(), QStringLiteral("a.txt"));
    QCOMPARE(job->conflictExisting().value("size").toDouble(), 3.0);
    job->resolve(FileJob::KeepBoth);
    QVERIFY(!job->conflictPending());

    QSignalSpy finished(job, &FileJob::finished);
    QTRY_VERIFY(!job->running());
    QVERIFY2(job->ok(), qPrintable(job->message()));
    QCOMPARE(job->created(), (QStringList{home("work/to/a (2).txt"), home("work/to/b.txt")}));
    QCOMPARE(job->progress(), 1.0);
    QCOMPARE(files.jobs().size(), 0);

    // A move without questions
    job = files.move({home(QStringLiteral("work/from/b.txt"))}, home(QStringLiteral("work/to")), QStringLiteral("replace"));
    QTRY_VERIFY(!job->running());
    QVERIFY(job->ok());
    QVERIFY(!QFile::exists(home(QStringLiteral("work/from/b.txt"))));
}

void TestFiles::cancelAtTheQuestion()
{
    write(home(QStringLiteral("work/from/a.txt")), "new");
    write(home(QStringLiteral("work/to/a.txt")), "old");
    Files files;
    FileJob *job = files.copy({home(QStringLiteral("work/from/a.txt"))}, home(QStringLiteral("work/to")));
    QTRY_VERIFY(job->conflictPending());
    // Cancelling the job answers its question
    job->cancel();
    QTRY_VERIFY(!job->running());
    QVERIFY(!job->ok());
    QVERIFY(job->cancelled());
    QFile old(home(QStringLiteral("work/to/a.txt")));
    QVERIFY(old.open(QIODevice::ReadOnly));
    QCOMPARE(old.readAll(), QByteArray("old"));
}

void TestFiles::searchBelowAFolder()
{
    write(home(QStringLiteral("work/Invoice.pdf")));
    write(home(QStringLiteral("work/deep/er/invoice.pdf")));
    write(home(QStringLiteral("work/deep/notes.txt")));
    FolderModel model;
    model.setPath(home(QStringLiteral("work")));
    model.setQuery(QStringLiteral("invoice"));
    QTRY_VERIFY(!model.loading());
    QCOMPARE(model.contentQuery(), QStringLiteral("invoice"));
    // The same letters: the capital first
    QCOMPARE(names(model), (QStringList{"Invoice.pdf", "invoice.pdf"}));
    // Two entries of the same name: rows of their own (keyed by path)
    model.selectAll();
    QCOMPARE(model.selectedCount(), 2);
    QCOMPARE(model.get(1).value("location").toString(), home(QStringLiteral("work/deep/er")));
}

void TestFiles::theTrashAsAFolder()
{
    write(home(QStringLiteral("work/old.txt")), "old");
    FolderModel trash;
    trash.setPath(QStringLiteral("trash:"));
    QTRY_VERIFY(!trash.loading());
    QVERIFY(trash.isTrash());
    const int before = trash.count();

    Files files;
    FileJob *job = files.trash({home(QStringLiteral("work/old.txt"))});
    QTRY_VERIFY(!job->running());
    QVERIFY2(job->ok(), qPrintable(job->message()));
    QTRY_COMPARE(trash.count(), before + 1);
    const int row = trash.indexOfName(QStringLiteral("old.txt"));
    QVERIFY(row >= 0);
    const QVariantMap item = trash.get(row);
    QCOMPARE(item.value("originalPath").toString(), home(QStringLiteral("work/old.txt")));
    QCOMPARE(item.value("location").toString(), home(QStringLiteral("work")));
    QVERIFY(QFile::exists(item.value("path").toString())); // the file in the trash

    trash.select(row);
    job = files.restore(trash.selectedTrashIds());
    QTRY_VERIFY(!job->running());
    QVERIFY(job->ok());
    QCOMPARE(job->created(), QStringList{home(QStringLiteral("work/old.txt"))});
    QTRY_COMPARE(trash.count(), before);
    QCOMPARE(trash.selectedCount(), 0);
}

void TestFiles::aFolderThatIsNotThere()
{
    FolderModel model;
    model.setPath(home(QStringLiteral("nothing")));
    QTRY_VERIFY(!model.error().isEmpty());
    QVERIFY(!model.loading());
    QCOMPARE(model.count(), 0);
    // Not a path at all: nothing, at once
    model.setPath(QStringLiteral("start"));
    QVERIFY(model.error().isEmpty());
    QVERIFY(!model.loading());
}

void TestFiles::bookmarksLive()
{
    QDir().mkpath(home(QStringLiteral("work/Projects")));
    Files files;
    QSignalSpy changed(&files, &Files::bookmarksChanged);
    QTRY_VERIFY(files.places().size() > 0);
    const auto names = [&files] {
        QStringList list;
        for (const QVariant &b : files.bookmarks())
            list.append(b.toMap().value("name").toString());
        return list;
    };
    const QString path = home(QStringLiteral("work/Projects"));
    QVERIFY(files.bookmarkOf(path).isEmpty());

    // Through the QML API (callbacks need an engine; the connection's own answers here)
    QString error = "none yet";
    FilesConnection::instance()->addBookmark(path, {}, {}, this, [&](const QString &e) { error = e; });
    QTRY_COMPARE(error, QString());
    // The folder's name first
    QTRY_COMPARE(names(), QStringList{"Projects"});
    const QString id = files.bookmarkOf(path).value("id").toString();
    QVERIFY(!id.isEmpty());

    // A label of the user's, other than the folder's name
    error = "none yet";
    FilesConnection::instance()->renameBookmark(id, "Work in progress", this, [&](const QString &e) { error = e; });
    QTRY_COMPARE(error, QString());
    QTRY_COMPARE(names(), QStringList{"Work in progress"});
    QCOMPARE(files.bookmarkOf(path).value("path").toString(), path);

    // Hiding a standard place
    const QString music = files.places().first().toMap().value("path").toString();
    error = "none yet";
    FilesConnection::instance()->setPlaceHidden(music, true, this, [&](const QString &e) { error = e; });
    QTRY_COMPARE(error, QString());
    QTRY_VERIFY(files.places().first().toMap().value("hidden").toBool());
    FilesConnection::instance()->setPlaceHidden(music, false, this, [&](const QString &) {});
    QTRY_VERIFY(!files.places().first().toMap().value("hidden").toBool());

    error = "none yet";
    FilesConnection::instance()->removeBookmark(id, this, [&](const QString &e) { error = e; });
    QTRY_COMPARE(error, QString());
    QTRY_VERIFY(files.bookmarks().isEmpty());
    QVERIFY(changed.count() >= 3);
}

void TestFiles::aRestartOfTheService()
{
    write(home(QStringLiteral("work/a.txt")));
    FolderModel model;
    model.setPath(home(QStringLiteral("work")));
    QTRY_VERIFY(!model.loading());

    stopService();
    QTRY_VERIFY(!FilesConnection::instance()->isConnected());
    // The rows stay while the service is away
    QCOMPARE(names(model), QStringList{"a.txt"});
    write(home(QStringLiteral("work/b.txt")));
    startService();
    QTRY_VERIFY_WITH_TIMEOUT(FilesConnection::instance()->isConnected(), 5000);
    // Subscribed again: what changed meanwhile is there
    QTRY_COMPARE(names(model), (QStringList{"a.txt", "b.txt"}));
}

QTEST_GUILESS_MAIN(TestFiles)

#include "tst_files.moc"
