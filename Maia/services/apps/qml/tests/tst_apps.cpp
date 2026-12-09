// Maia.Apps against the real apps service, started with data and config directories of its own:
// fake applications are scripts that write what they got.

// Plain string literals in the expectations
#undef QT_NO_CAST_FROM_ASCII

#include "AppCatalog.h"
#include "Apps.h"
#include "AppsConnection.h"
#include "AppsModel.h"
#include "FavoritesModel.h"
#include "PinnedApps.h"

#include <JsFunction.h>

#include <QAbstractItemModelTester>
#include <QJSEngine>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QProcess>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <memory>
#include <thread>

using namespace MaiaApps;

class TestApps : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase();
    void cleanupTestCase();
    void theApplications();
    void whatOpensAType();
    void launchingAndOpening();
    void aNewApplication();
    void favourites();
    void pinnedApps();
    void folding();
    void searching();
    void searchResultsOnly();
    void quietChanges();
    void manyApplications();
    void aJsFunctionInAnotherThread();
    void terminals();

private:
    void fakeApp(const QString &id, const QString &name, const QString &args, const QString &mimeTypes, bool noDisplay = false);
    // A desktop entry of these lines (after Type=Application), in data/applications/<id>
    void entry(const QString &id, const QString &lines);
    static QStringList names(const AppsModel &model);
    QStringList ran(const QString &app, int lines);

    std::unique_ptr<QTemporaryDir> m_root;
    QString m_socket;
    std::unique_ptr<QProcess> m_service;
};

void TestApps::fakeApp(const QString &id, const QString &name, const QString &args, const QString &mimeTypes, bool noDisplay)
{
    const QString root = m_root->path();
    QDir().mkpath(root + "/bin");
    QDir().mkpath(root + "/data/applications");
    const QString program = root + "/bin/" + name.toLower();
    QFile script(program);
    QVERIFY(script.open(QIODevice::WriteOnly));
    script.write(QStringLiteral("#!/bin/sh\nprintf '%s\\n' \"token=$XDG_ACTIVATION_TOKEN\" \"$@\" >> '%1/ran-%2'\n")
                     .arg(root, name.toLower())
                     .toUtf8());
    script.close();
    script.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
    QFile entry(root + "/data/applications/" + id);
    QVERIFY(entry.open(QIODevice::WriteOnly));
    entry.write(QStringLiteral("[Desktop Entry]\nType=Application\nName=%1\nGenericName=%1 program\nExec=%2 %3\nMimeType=%4\nIcon=%5\n%6")
                    .arg(name, program, args, mimeTypes, name.toLower(), noDisplay ? "NoDisplay=true\n" : "")
                    .toUtf8());
}

void TestApps::entry(const QString &id, const QString &lines)
{
    const QString path = m_root->path() + "/data/applications/" + id;
    QDir().mkpath(QFileInfo(path).path());
    QFile file(path);
    QVERIFY(file.open(QIODevice::WriteOnly));
    file.write(("[Desktop Entry]\nType=Application\nExec=/bin/true\n" + lines).toUtf8());
}

QStringList TestApps::names(const AppsModel &model)
{
    QStringList out;
    for (int row = 0; row < model.count(); ++row)
        out.append(model.data(model.index(row), AppsModel::NameRole).toString());
    return out;
}

QStringList TestApps::ran(const QString &app, int lines)
{
    QStringList got;
    QElapsedTimer timer;
    timer.start();
    while (timer.elapsed() < 5000) {
        QFile file(m_root->path() + "/ran-" + app);
        if (file.open(QIODevice::ReadOnly)) {
            got = QString::fromUtf8(file.readAll()).split('\n', Qt::SkipEmptyParts);
            if (got.size() >= lines)
                return got;
        }
        QTest::qWait(10);
    }
    return got;
}

void TestApps::initTestCase()
{
    m_root = std::make_unique<QTemporaryDir>();
    QVERIFY(m_root->isValid());
    const QString root = m_root->path();
    QDir().mkpath(root + "/config");
    fakeApp("editor.desktop", "Editor", "%F", "text/plain;");
    fakeApp("viewer.desktop", "Viewer", "%U", "image/png;text/plain;");
    fakeApp("helper.desktop", "Helper", "%f", "image/png;", true);
    QString runtime = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (runtime.isEmpty())
        runtime = "/tmp";
    m_socket = runtime + QStringLiteral("/mat-%1.sock").arg(QCoreApplication::applicationPid());
    qputenv("MAIA_APPS_SOCKET", m_socket.toUtf8());

    m_service = std::make_unique<QProcess>();
    // Nothing of a Maia session around the test (MAIA_LOG_FILE would truncate the user's log)
    QProcessEnvironment environment;
    environment.insert("PATH", "/usr/bin:/bin");
    environment.insert("HOME", root + "/home");
    environment.insert("XDG_DATA_HOME", root + "/data");
    environment.insert("XDG_DATA_DIRS", root + "/system");
    environment.insert("XDG_CONFIG_HOME", root + "/config");
    environment.insert("XDG_CONFIG_DIRS", root + "/system-config");
    environment.insert("LANG", "C.UTF-8");
    environment.insert("MAIA_APPS_SOCKET", m_socket);
    m_service->setProcessEnvironment(environment);
    m_service->setProcessChannelMode(QProcess::ForwardedErrorChannel);
    m_service->start(QStringLiteral(MAIA_APPS_SERVICE), {});
    QVERIFY(m_service->waitForStarted());
    QTRY_VERIFY_WITH_TIMEOUT(AppsConnection::instance()->isConnected(), 5000);
}

void TestApps::cleanupTestCase()
{
    if (m_service) {
        // Our own child, by its handle
        m_service->terminate();
        if (!m_service->waitForFinished(3000))
            m_service->kill();
    }
    QFile::remove(m_socket);
}

void TestApps::theApplications()
{
    QTRY_COMPARE(AppsConnection::instance()->apps().size(), 3);
    AppsModel model;
    QAbstractItemModelTester tester(&model, QAbstractItemModelTester::FailureReportingMode::QtTest);
    // Not for menus: only with showHidden
    QCOMPARE(model.count(), 2);
    QCOMPARE(model.get(0).value("name").toString(), QStringLiteral("Editor"));
    model.setShowHidden(true);
    QCOMPARE(model.count(), 3);
    model.setFilter("view");
    QCOMPARE(model.count(), 1);
    QCOMPARE(model.data(model.index(0), AppsModel::IdRole).toString(), QStringLiteral("viewer.desktop"));
    model.setFilter("PROGRAM"); // the generic name
    QCOMPARE(model.count(), 3);
    model.setFilter({});
    // Those that open the type first
    model.setMimeType("image/png");
    QCOMPARE(model.get(0).value("name").toString(), QStringLiteral("Helper"));
    QCOMPARE(model.get(1).value("name").toString(), QStringLiteral("Viewer"));
    QVERIFY(model.data(model.index(1), AppsModel::OpensTypeRole).toBool());
    QVERIFY(!model.data(model.index(2), AppsModel::OpensTypeRole).toBool());
    QCOMPARE(Apps().app("editor.desktop").value("icon").toString(), QStringLiteral("editor"));
}

void TestApps::whatOpensAType()
{
    QString defaultApp = "none yet";
    QList<AppData> apps;
    AppsConnection::instance()->appsFor("text/plain", this, [&](const QString &d, const QList<AppData> &a) {
        defaultApp = d;
        apps = a;
    });
    QTRY_COMPARE(defaultApp, QStringLiteral("editor.desktop"));
    QCOMPARE(apps.size(), 2);

    QString error = "none yet";
    AppsConnection::instance()->setDefault("text/plain", "viewer.desktop", this, [&](const QString &e) { error = e; });
    QTRY_COMPARE(error, QString());
    defaultApp = "none yet";
    AppsConnection::instance()->appsFor("text/plain", this, [&](const QString &d, const QList<AppData> &) { defaultApp = d; });
    QTRY_COMPARE(defaultApp, QStringLiteral("viewer.desktop"));
    // Back to the system's choice
    error = "none yet";
    AppsConnection::instance()->setDefault("text/plain", {}, this, [&](const QString &e) { error = e; });
    QTRY_COMPARE(error, QString());
}

void TestApps::launchingAndOpening()
{
    const QString file = m_root->path() + "/notes.txt";
    QFile notes(file);
    QVERIFY(notes.open(QIODevice::WriteOnly));
    notes.write("notes");
    notes.close();

    QString error = "none yet";
    AppsConnection::instance()->launch("editor.desktop", {file}, "token-7", this, [&](const QString &e) { error = e; });
    QTRY_COMPARE(error, QString());
    QCOMPARE(ran("editor", 2), (QStringList{"token=token-7", file}));

    error = "none yet";
    AppsConnection::instance()->open({file}, {}, this, [&](const QString &e) { error = e; });
    QTRY_COMPARE(error, QString());
    // The user's earlier choice stays first among the associations: the viewer (%U, a URL)
    QCOMPARE(ran("viewer", 2), (QStringList{"token=", "file://" + file}));

    error = "none yet";
    AppsConnection::instance()->launch("missing.desktop", {}, {}, this, [&](const QString &e) { error = e; });
    QTRY_VERIFY(error != QStringLiteral("none yet"));
    QVERIFY(error.contains("not installed"));

    // From QML's side: no window, no token; it still starts
    Apps apps;
    apps.launch("viewer.desktop", {file});
    QCOMPARE(ran("viewer", 4).mid(2), (QStringList{"token=", "file://" + file}));
}

void TestApps::aNewApplication()
{
    AppsModel model;
    const int before = model.count();
    fakeApp("zebra.desktop", "Zebra", "%F", "image/png;");
    QTRY_COMPARE_WITH_TIMEOUT(model.count(), before + 1, 5000);
    QCOMPARE(model.get(model.count() - 1).value("name").toString(), QStringLiteral("Zebra"));
}

void TestApps::favourites()
{
    FavoritesModel favorites;
    QAbstractItemModelTester tester(&favorites, QAbstractItemModelTester::FailureReportingMode::QtTest);
    QSignalSpy resets(&favorites, &QAbstractItemModel::modelReset);
    QCOMPARE(favorites.count(), 0);
    auto ids = [&] {
        QStringList out;
        for (int row = 0; row < favorites.count(); ++row)
            out.append(favorites.data(favorites.index(row), AppsModel::IdRole).toString());
        return out;
    };

    favorites.add("viewer.desktop");
    favorites.add("editor.desktop");
    QTRY_COMPARE(ids(), (QStringList{"viewer.desktop", "editor.desktop"}));
    // Before another one; one already there moves (a row moved, not the list built again)
    favorites.add("zebra.desktop", "editor.desktop");
    QTRY_COMPARE(ids(), (QStringList{"viewer.desktop", "zebra.desktop", "editor.desktop"}));
    favorites.add("viewer.desktop");
    QTRY_COMPARE(ids(), (QStringList{"zebra.desktop", "editor.desktop", "viewer.desktop"}));
    QCOMPARE(resets.count(), 0);
    // Another model of the same process sees the same list at once
    FavoritesModel other;
    QCOMPARE(other.count(), 3);

    // Not installed: refused
    QString error = "none yet";
    AppsConnection::instance()->addFavorite("missing.desktop", {}, this, [&](const QString &e) { error = e; });
    QTRY_VERIFY(error != QStringLiteral("none yet"));
    QVERIFY(error.contains("not installed"));

    // Uninstalled: no row, still a favourite (back when installed again)
    const QString zebra = m_root->path() + "/data/applications/zebra.desktop";
    QFile entry(zebra);
    QVERIFY(entry.open(QIODevice::ReadOnly));
    const QByteArray text = entry.readAll();
    entry.close();
    QVERIFY(QFile::remove(zebra));
    QTRY_COMPARE_WITH_TIMEOUT(ids(), (QStringList{"editor.desktop", "viewer.desktop"}), 5000);
    QVERIFY(favorites.ids().contains("zebra.desktop"));
    QVERIFY(entry.open(QIODevice::WriteOnly));
    entry.write(text);
    entry.close();
    QTRY_COMPARE_WITH_TIMEOUT(ids(), (QStringList{"zebra.desktop", "editor.desktop", "viewer.desktop"}), 5000);

    for (const QString &id : favorites.ids())
        favorites.remove(id);
    QTRY_COMPARE(favorites.count(), 0);
    QVERIFY(favorites.ids().isEmpty());
    // Saved by the service, in its own file of the settings
    QVERIFY(QFile::exists(m_root->path() + "/config/maia/" MAIA_VERSION_DIR "/maia-apps-service.json"));
}

void TestApps::pinnedApps()
{
    auto ids = [](const AppsModel &model) {
        QStringList out;
        for (int row = 0; row < model.count(); ++row)
            out.append(model.data(model.index(row), AppsModel::IdRole).toString());
        return out;
    };
    auto make = [](PinnedApps &pins, PinnedApps::Scope scope, const QString &frontend, const QString &panel,
                   const QVariantList &defaults) {
        pins.classBegin();
        pins.setScope(scope);
        pins.setFrontend(frontend);
        pins.setPanel(panel);
        pins.setDefaults(defaults);
        pins.componentComplete();
    };

    // A list never saved starts as the defaults: the first installed of each group
    PinnedApps pins;
    QAbstractItemModelTester tester(&pins, QAbstractItemModelTester::FailureReportingMode::QtTest);
    QSignalSpy resets(&pins, &QAbstractItemModel::modelReset);
    make(pins, PinnedApps::Frontend, "org.maia.test", "taskbar",
         {QStringList{"missing.desktop", "editor.desktop"}, QStringLiteral("viewer.desktop")});
    QTRY_COMPARE(pins.ids(), (QStringList{"editor.desktop", "viewer.desktop"}));
    QCOMPARE(ids(pins), (QStringList{"editor.desktop", "viewer.desktop"}));
    QCOMPARE(pins.launcherUrls(), (QStringList{"applications:editor.desktop", "applications:viewer.desktop"}));

    // Shown at once, before the service answers, and never back while it does
    QList<QStringList> shown;
    connect(&pins, &PinnedApps::idsChanged, this, [&] { shown.append(pins.ids()); });
    QSignalSpy inserted(&pins, &QAbstractItemModel::rowsInserted);
    pins.pin("zebra.desktop", "editor.desktop");
    QCOMPARE(pins.ids(), (QStringList{"zebra.desktop", "editor.desktop", "viewer.desktop"}));
    QCOMPARE(inserted.count(), 1);
    pins.pin("viewer.desktop", "zebra.desktop");
    QCOMPARE(pins.ids(), (QStringList{"viewer.desktop", "zebra.desktop", "editor.desktop"}));
    QTest::qWait(300);
    QCOMPARE(pins.ids(), (QStringList{"viewer.desktop", "zebra.desktop", "editor.desktop"}));
    for (const QStringList &list : std::as_const(shown))
        QVERIFY2(list.contains("zebra.desktop"), qPrintable(list.join(',')));
    QCOMPARE(resets.count(), 0);

    // Another model of the same list sees it at once (one subscription); other defaults do not
    // replace a saved list
    PinnedApps same;
    make(same, PinnedApps::Frontend, "org.maia.test", "taskbar", {QStringLiteral("browser.desktop")});
    QCOMPARE(same.ids(), pins.ids());
    // The same panel, another scope or frontend: other lists
    PinnedApps global;
    make(global, PinnedApps::Global, "org.maia.test", "taskbar", {});
    PinnedApps otherFrontend;
    make(otherFrontend, PinnedApps::Frontend, "org.maia.other", "taskbar", {});
    QTest::qWait(200);
    QVERIFY(global.ids().isEmpty());
    QVERIFY(otherFrontend.ids().isEmpty());

    // Refused: shown at once, then what the service has, and the callback says why
    QJSEngine engine;
    engine.globalObject().setProperty("pins", engine.newQObject(&pins));
    engine.setObjectOwnership(&pins, QJSEngine::CppOwnership);
    QJSValue call = engine.evaluate("pins.pin('missing.desktop', '', function (error) { refused = error })");
    QVERIFY2(!call.isError(), qPrintable(call.toString()));
    QTRY_VERIFY(engine.globalObject().hasProperty("refused"));
    QVERIFY(engine.globalObject().property("refused").toString().contains("not installed"));
    QCOMPARE(pins.ids(), (QStringList{"viewer.desktop", "zebra.desktop", "editor.desktop"}));

    // Uninstalled: no row and no launcher, still pinned
    const QString zebra = m_root->path() + "/data/applications/zebra.desktop";
    QFile entry(zebra);
    QVERIFY(entry.open(QIODevice::ReadOnly));
    const QByteArray text = entry.readAll();
    entry.close();
    QVERIFY(QFile::remove(zebra));
    QTRY_COMPARE_WITH_TIMEOUT(ids(pins), (QStringList{"viewer.desktop", "editor.desktop"}), 5000);
    QCOMPARE(pins.launcherUrls(), (QStringList{"applications:viewer.desktop", "applications:editor.desktop"}));
    QVERIFY(pins.ids().contains("zebra.desktop"));
    QVERIFY(entry.open(QIODevice::WriteOnly));
    entry.write(text);
    entry.close();
    QTRY_COMPARE_WITH_TIMEOUT(ids(pins), (QStringList{"viewer.desktop", "zebra.desktop", "editor.desktop"}), 5000);

    pins.unpin("viewer.desktop");
    QCOMPARE(pins.ids(), (QStringList{"zebra.desktop", "editor.desktop"}));
    QTRY_COMPARE(same.ids(), (QStringList{"zebra.desktop", "editor.desktop"}));
    // Saved by the service, in its own file
    // Saved in the service's own file, with its other settings
    const QString saved = m_root->path() + "/config/maia/" MAIA_VERSION_DIR "/maia-apps-service.json";
    auto savedList = [&] {
        QFile file(saved);
        if (!file.open(QIODevice::ReadOnly))
            return QStringList();
        const QJsonArray list = QJsonDocument::fromJson(file.readAll()).object().value("pins").toObject().value("frontends").toObject().value("org.maia.test").toObject().value("taskbar").toArray();
        QStringList out;
        for (const QJsonValue &id : list)
            out.append(id.toString());
        return out;
    };
    QTRY_COMPARE(savedList(), (QStringList{"zebra.desktop", "editor.desktop"}));
}

void TestApps::folding()
{
    QCOMPARE(AppCatalog::fold("Żółw ŁÓDŹ"), QStringLiteral("zolw lodz"));
    QCOMPARE(AppCatalog::fold("Straße Æsir"), QStringLiteral("strasse aesir"));
    // Words as people see them, folded
    QCOMPARE(AppCatalog::query("  LibreOffice  text-Edytor ").words, (QStringList{"libre", "office", "text", "edytor"}));
    QVERIFY(AppCatalog::query(" -  ").isEmpty());

    // In the order of the language (numbers as numbers), whatever the order they came in
    auto catalog = AppCatalog::build({{.id = "b.desktop", .name = "App 10"}, {.id = "a.desktop", .name = "app 9"}, {.id = "c.desktop", .name = "Ábaco"}});
    QCOMPARE(catalog->at(0).name, QStringLiteral("Ábaco"));
    QCOMPARE(catalog->at(1).name, QStringLiteral("app 9"));
    QCOMPARE(catalog->at(2).name, QStringLiteral("App 10"));
    QCOMPARE(catalog->find("b.desktop")->name, QStringLiteral("App 10"));
    QCOMPARE(catalog->find("none.desktop"), nullptr);
}

void TestApps::searching()
{
    entry("org.libreoffice.writer.desktop", "Name=LibreOffice Writer\nGenericName=Word Processor\nKeywords=Text;Document;\nIcon=writer\n");
    entry("org.kde.kwrite.desktop", "Name=KWrite\nGenericName=Text Editor\nComment=A simple text editor\n");
    entry("org.kde.konsole2.desktop", "Name=Terminal Emulator\nKeywords=shell;prompt;\n");
    entry("zolw.desktop", "Name=Żółw\nComment=Rysuje żółwiem\n");
    AppsModel model;
    QAbstractItemModelTester tester(&model, QAbstractItemModelTester::FailureReportingMode::QtTest);
    QTRY_VERIFY_WITH_TIMEOUT(model.indexOf("zolw.desktop") >= 0 && model.indexOf("org.kde.kwrite.desktop") >= 0
                                 && model.indexOf("org.libreoffice.writer.desktop") >= 0 && model.indexOf("org.kde.konsole2.desktop") >= 0,
                             5000);

    // The start of a word of the name ("Office"), before what only the generic name has
    model.setFilter("off");
    QCOMPARE(names(model), (QStringList{"LibreOffice Writer"}));
    // The start of a word of the name before what is inside a name
    model.setFilter("writ");
    QCOMPARE(names(model), (QStringList{"LibreOffice Writer", "KWrite"}));
    // The generic name before a keyword, before the comment
    model.setFilter("text");
    QCOMPARE(names(model), (QStringList{"KWrite", "LibreOffice Writer"}));
    // A keyword; the program of the id
    model.setFilter("prompt");
    QCOMPARE(names(model), (QStringList{"Terminal Emulator"}));
    model.setFilter("konsole2");
    QCOMPARE(names(model), (QStringList{"Terminal Emulator"}));
    // Diacritics and case aside, both ways
    model.setFilter("ZOLW");
    QCOMPARE(names(model), (QStringList{"Żółw"}));
    model.setFilter("żółw");
    QCOMPARE(names(model), (QStringList{"Żółw"}));
    // Every word must match
    model.setFilter("text proc");
    QCOMPARE(names(model), (QStringList{"LibreOffice Writer"}));
    model.setFilter("text nothing");
    QCOMPARE(model.count(), 0);
    // Among equal places the shorter name first
    model.setFilter("e");
    QVERIFY(model.count() >= 2);
    QCOMPARE(names(model).first(), QStringLiteral("Editor"));
}

void TestApps::searchResultsOnly()
{
    AppsModel model;
    model.setOnlyMatches(true);
    QCOMPARE(model.count(), 0);
    model.setFilter("kwr");
    QCOMPARE(names(model), (QStringList{"KWrite"}));
    model.setFilter("  ");
    QCOMPARE(model.count(), 0);
}

void TestApps::quietChanges()
{
    // Typing and deleting moves, inserts and removes rows: the view keeps its delegates
    AppsModel model;
    QAbstractItemModelTester tester(&model, QAbstractItemModelTester::FailureReportingMode::QtTest);
    QSignalSpy resets(&model, &QAbstractItemModel::modelReset);
    QSignalSpy filterChanged(&model, &AppsModel::filterChanged);
    const QStringList all = names(model);
    // The rows already follow the filter when it says it changed
    int countAtSignal = -1;
    connect(&model, &AppsModel::filterChanged, this, [&] { countAtSignal = model.count(); });
    for (const QString &text : {"w", "wr", "wri", "wr", "w", "", "t", "te", "tex", "text", "te", ""}) {
        model.setFilter(text);
        QCOMPARE(countAtSignal, model.count());
    }
    QCOMPARE(resets.count(), 0);
    QCOMPARE(filterChanged.count(), 12);
    QCOMPARE(names(model), all);

    // An application installed while the list is shown: one row in its place
    QSignalSpy inserted(&model, &QAbstractItemModel::rowsInserted);
    entry("aardvark.desktop", "Name=Aardvark\n");
    QTRY_COMPARE_WITH_TIMEOUT(model.count(), all.size() + 1, 5000);
    QCOMPARE(inserted.count(), 1);
    QCOMPARE(names(model).first(), QStringLiteral("Aardvark"));
    QCOMPARE(resets.count(), 0);
}

void TestApps::manyApplications()
{
    // More applications than a usual system has, each with keywords and a comment
    constexpr int kMany = 800;
    for (int i = 0; i < kMany; ++i) {
        entry(QStringLiteral("bulk/app%1.desktop").arg(i),
              QStringLiteral("Name=Bulk Program %1\nGenericName=Generic Tool %2\nComment=Does thing number %1 with ąę\nKeywords=alpha%1;beta;\n")
                  .arg(i)
                  .arg(i % 37));
    }
    AppsModel model;
    // Entries of a subdirectory are "bulk-app0.desktop"
    QTRY_VERIFY_WITH_TIMEOUT(model.indexOf(QStringLiteral("bulk-app%1.desktop").arg(kMany - 1)) >= 0, 10000);
    const int total = model.count();
    QVERIFY(total > kMany);

    // Each key typed and deleted: well under a frame (16 ms), in the GUI thread, also in a debug
    // build (a few runs of new rows at once, "ąę" after "alpha7": the runs go in whole)
    QElapsedTimer timer;
    qint64 slowest = 0;
    for (const QString &text : {"b", "bu", "bul", "bulk", "bulk ", "bulk p", "bulk pr", "bulk pro", "bulk pro", "bulk pr", "bulk", "b", "",
                                "g", "ge", "gen", "too", "tool 3", "beta", "alpha7", "ąę", "x", ""}) {
        timer.start();
        model.setFilter(text);
        slowest = std::max(slowest, timer.nsecsElapsed());
    }
    qInfo() << "slowest filter change with" << total << "applications:" << slowest / 1000 << "us";
    QVERIFY2(slowest < 8'000'000, qPrintable(QStringLiteral("%1 us").arg(slowest / 1000)));
    QCOMPARE(model.count(), total);
    // Numbers as numbers
    model.setFilter("bulk program");
    QCOMPARE(model.get(0).value("name").toString(), QStringLiteral("Bulk Program 0"));
    QCOMPARE(model.get(2).value("name").toString(), QStringLiteral("Bulk Program 2"));
}

void TestApps::aJsFunctionInAnotherThread()
{
    // Copied, dropped there, even the last handle: the engine's value is destroyed in its thread
    QJSEngine engine;
    JsFunction function(engine.evaluate("(function (x) { return x + 1 })"));
    QVERIFY(function.isCallable());
    std::thread([copy = function] { JsFunction more = copy; }).join();
    QCOMPARE(function.call({41}).toInt(), 42);
    std::thread([last = std::move(function)] {}).join();
    QCoreApplication::processEvents();
    engine.collectGarbage();
    QVERIFY(!JsFunction(QJSValue(3)).isCallable());
}

void TestApps::terminals()
{
    // A terminal named like Konsole: its folder option is Konsole's
    const QString root = m_root->path();
    const QString program = root + "/bin/konsole";
    QFile script(program);
    QVERIFY(script.open(QIODevice::WriteOnly));
    script.write(QStringLiteral("#!/bin/sh\nprintf '%s\\n' \"pwd=$(pwd)\" \"$@\" >> '%1/ran-konsole'\n").arg(root).toUtf8());
    script.close();
    script.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
    QFile entry(root + "/data/applications/org.kde.konsole.desktop");
    QVERIFY(entry.open(QIODevice::WriteOnly));
    entry.write(QStringLiteral("[Desktop Entry]\nType=Application\nName=Konsole\nExec=%1\nCategories=System;TerminalEmulator;\n").arg(program).toUtf8());
    entry.close();

    Apps apps;
    QTRY_COMPARE_WITH_TIMEOUT(apps.terminals().size(), 1, 5000);
    QCOMPARE(apps.defaultTerminal(), QStringLiteral("org.kde.konsole.desktop"));
    apps.openTerminal(root);
    QCOMPARE(ran("konsole", 3), (QStringList{"pwd=" + root, "--workdir", root}));
}

QTEST_GUILESS_MAIN(TestApps)

#include "tst_apps.moc"
