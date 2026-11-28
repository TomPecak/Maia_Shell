// Maia.Apps against the real apps service, started with data and config directories of its own:
// fake applications are scripts that write what they got.

// Plain string literals in the expectations
#undef QT_NO_CAST_FROM_ASCII

#include "Apps.h"
#include "AppsConnection.h"
#include "AppsModel.h"

#include <QAbstractItemModelTester>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QProcess>
#include <QTemporaryDir>
#include <QTest>

#include <memory>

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
    void terminals();

private:
    void fakeApp(const QString &id, const QString &name, const QString &args, const QString &mimeTypes, bool noDisplay = false);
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
