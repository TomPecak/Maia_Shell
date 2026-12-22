// Maia.Frontends against the real session service: a test session (a fake compositor) whose shell
// is this program itself (--fake-shell), saying through the module that its frontend is on screen,
// as appMaiaServer does. Checks what a menu or a settings page sees: the frontends, the active one,
// a switch answered once the new shell is on screen, a shell that never shows itself, rows changed
// one by one (never a reset), and no service.

#include "Frontends.h"
#include "FrontendsConnection.h"
#include "FrontendsModel.h"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QJSEngine>
#include <QProcess>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace MaiaFrontends;

namespace {

const char *compositorScript = R"(#!/bin/sh
READY="$1"
trap 'exit 0' TERM
WAYLAND_DISPLAY=wayland-test DISPLAY=:42 sh -c "$READY"
while :; do sleep 0.05; done
)";

void writeFile(const QString &path, const QByteArray &content)
{
    QFile file(path);
    QVERIFY(file.open(QIODevice::WriteOnly));
    file.write(content);
}

void installFrontend(const QString &root, const QByteArray &id, const QByteArray &name)
{
    const QString dir = root + QLatin1Char('/') + QString::fromUtf8(name);
    QVERIFY(QDir().mkpath(dir + QStringLiteral("/shell")));
    writeFile(dir + QStringLiteral("/shell/Main.qml"), "import QtQuick\nItem {}\n");
    writeFile(dir + QStringLiteral("/metadata.json"),
              R"({ "KPlugin": { "Id": ")" + id + R"(", "Name": ")" + name
                  + R"(", "Description": "The )" + name + R"( frontend", "FormFactors": ["desktop"] }, "X-Maia-Entry": "shell/Main.qml" })");
}

QStringList column(const FrontendsModel &model, int role)
{
    QStringList out;
    for (int row = 0; row < model.rowCount(); ++row)
        out.append(model.index(row).data(role).toString());
    return out;
}

// The shell of the test session: says that its frontend is on screen (the one "org.maia.late"
// never does), writes down which one it runs, and runs until it is ended
int fakeShell(int argc, char **argv)
{
    QCoreApplication app(argc, argv);
    const QString frontend = qEnvironmentVariable("MAIA_FRONTEND");
    QFile log(QString::fromLocal8Bit(argv[2]));
    if (log.open(QIODevice::Append)) {
        log.write(QStringLiteral("shell %1 %2\n").arg(QCoreApplication::applicationPid()).arg(frontend).toUtf8());
        log.close();
    }
    if (frontend != QLatin1String("org.maia.late"))
        FrontendsConnection::instance()->reportShown(frontend);
    return app.exec();
}

} // namespace

class TestFrontends : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase();
    void theFrontendsAsAMenuSeesThem();
    void aSwitch();
    void aShellThatNeverShowsItself();
    void withoutTheService();
    void cleanupTestCase();

private:
    // /tmp, short: AF_UNIX paths are limited to about 108 bytes
    QTemporaryDir m_dir{QStringLiteral("/tmp/msf-XXXXXX")};
    QProcess m_service;
};

void TestFrontends::initTestCase()
{
    QVERIFY(m_dir.isValid());
    const QString dir = m_dir.path();
    writeFile(dir + QStringLiteral("/compositor.sh"), compositorScript);
    installFrontend(dir + QStringLiteral("/frontends"), "org.maia.a", "Alpha");
    installFrontend(dir + QStringLiteral("/frontends"), "org.maia.b", "Beta");
    installFrontend(dir + QStringLiteral("/frontends"), "org.maia.late", "Late");
    writeFile(dir + QStringLiteral("/log"), "");
    writeFile(dir + QStringLiteral("/session.toml"),
              QStringLiteral("version = 1\n"
                             "[frontends]\ndirectories = [\"%1/frontends\"]\ndefault = \"org.maia.a\"\nswitch_timeout = 2\n"
                             "[compositor.fake]\ncommand = [\"sh\", \"%1/compositor.sh\"]\nready = \"argument\"\n"
                             "[[process]]\nname = \"appMaiaServer\"\nkind = \"shell\"\n"
                             "command = [\"%2\", \"--fake-shell\", \"%1/log\"]\nrestart = \"always\"\n")
                  .arg(dir, QCoreApplication::applicationFilePath())
                  .toUtf8());

    // Before the first use: the connection of the process reads it once
    const QString socket = dir + QStringLiteral("/f.sock");
    qputenv("MAIA_FRONTENDS_SOCKET", socket.toUtf8());

    // Nothing of the session this test runs in; the shell finds the test's socket in its environment
    QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
    for (const QString &name : env.keys()) {
        if (name.startsWith(QLatin1String("MAIA_")))
            env.remove(name);
    }
    env.insert(QStringLiteral("MAIA_SESSION_MANIFEST"), dir + QStringLiteral("/session.toml"));
    env.insert(QStringLiteral("MAIA_SESSION_SOCKET"), dir + QStringLiteral("/s.sock"));
    env.insert(QStringLiteral("MAIA_AUTOSTART_SOCKET"), dir + QStringLiteral("/a.sock"));
    env.insert(QStringLiteral("MAIA_FRONTENDS_SOCKET"), socket);
    env.insert(QStringLiteral("MAIA_CONFIG_DIR"), dir + QStringLiteral("/config"));
    env.insert(QStringLiteral("MAIA_SESSION_BACKEND"), QStringLiteral("fake"));
    env.insert(QStringLiteral("MAIA_SESSION_TEST"), QStringLiteral("1"));
    env.insert(QStringLiteral("MAIA_VERSION"), QStringLiteral("0.0.test"));
    env.insert(QStringLiteral("DBUS_SESSION_BUS_ADDRESS"), QStringLiteral("unix:path=/nonexistent"));
    env.insert(QStringLiteral("DBUS_SYSTEM_BUS_ADDRESS"), QStringLiteral("unix:path=/nonexistent"));
    m_service.setProcessEnvironment(env);
    m_service.setProcessChannelMode(QProcess::ForwardedErrorChannel);
    m_service.start(QStringLiteral(MAIA_SESSION_SERVICE), {QStringLiteral("--compositor"), QStringLiteral("fake")});
    QVERIFY(m_service.waitForStarted());
}

void TestFrontends::theFrontendsAsAMenuSeesThem()
{
    Frontends frontends;
    FrontendsModel *model = frontends.installed();
    QTRY_VERIFY_WITH_TIMEOUT(frontends.connected(), 10000);
    QTRY_COMPARE_WITH_TIMEOUT(column(*model, FrontendsModel::IdRole),
                              QStringList({QStringLiteral("org.maia.a"), QStringLiteral("org.maia.b"), QStringLiteral("org.maia.late")}), 5000);
    QCOMPARE(column(*model, FrontendsModel::NameRole), QStringList({QStringLiteral("Alpha"), QStringLiteral("Beta"), QStringLiteral("Late")}));
    QCOMPARE(model->index(0).data(FrontendsModel::DescriptionRole).toString(), QStringLiteral("The Alpha frontend"));
    QCOMPARE(model->index(0).data(FrontendsModel::FormFactorsRole).toStringList(), QStringList({QStringLiteral("desktop")}));
    QVERIFY(model->index(0).data(FrontendsModel::DirectoryRole).toString().endsWith(QLatin1String("/frontends/Alpha")));
    QCOMPARE(model->rowCount(), 3);
    // The default runs; the shell (this program) said through the module that it is on screen
    QCOMPARE(frontends.active(), QStringLiteral("org.maia.a"));
    QCOMPARE(frontends.activeName(), QStringLiteral("Alpha"));
    QVERIFY(model->index(0).data(FrontendsModel::ActiveRole).toBool());
    QTRY_COMPARE_WITH_TIMEOUT(frontends.phase(), Frontends::Running, 5000);
}

void TestFrontends::aSwitch()
{
    Frontends frontends;
    FrontendsModel *model = frontends.installed();
    QSignalSpy resets(model, &QAbstractItemModel::modelReset);
    QSignalSpy changes(model, &QAbstractItemModel::dataChanged);
    QJSEngine engine;
    // The test's object: never deleted by the engine
    QJSEngine::setObjectOwnership(&frontends, QJSEngine::CppOwnership);
    engine.globalObject().setProperty(QStringLiteral("frontends"), engine.newQObject(&frontends));
    QJSValue answers = engine.evaluate(QStringLiteral("var answers = []; answers"));

    // Every state seen (the switch may be over between two looks)
    QStringList seen;
    connect(&frontends, &Frontends::stateChanged, this, [&] {
        seen.append(QStringLiteral("%1 %2").arg(int(frontends.phase())).arg(frontends.pending()));
    });

    // From JavaScript, as a menu does; answered once Beta's shell is on screen
    engine.evaluate(QStringLiteral("frontends.switchTo('org.maia.b', error => answers.push('[' + error + ']'))"));
    QTRY_COMPARE_WITH_TIMEOUT(answers.property(QStringLiteral("length")).toInt(), 1, 10000);
    QVERIFY2(seen.contains(QStringLiteral("%1 org.maia.b").arg(int(Frontends::Switching))), qPrintable(seen.join(QLatin1String(", "))));
    QCOMPARE(answers.property(0).toString(), QStringLiteral("[]"));
    QCOMPARE(frontends.active(), QStringLiteral("org.maia.b"));
    QTRY_COMPARE_WITH_TIMEOUT(frontends.phase(), Frontends::Running, 5000);
    QVERIFY(frontends.pending().isEmpty());
    QVERIFY(!model->index(0).data(FrontendsModel::ActiveRole).toBool());
    QVERIFY(model->index(1).data(FrontendsModel::ActiveRole).toBool());
    // Rows changed one by one, never a reset
    QCOMPARE(resets.count(), 0);
    QVERIFY(changes.count() >= 2);
    // Remembered for the next login
    const auto settings = [this] {
        QFile file(m_dir.path() + QStringLiteral("/config/maia-session-service.json"));
        return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
    };
    QTRY_VERIFY2_WITH_TIMEOUT(settings().contains("org.maia.b"), settings().constData(), 5000);
}

void TestFrontends::aShellThatNeverShowsItself()
{
    Frontends frontends;
    QString answer;
    bool answered = false;
    FrontendsConnection::instance()->switchTo(QStringLiteral("org.maia.late"), this, [&](const QString &error) {
        answer = error;
        answered = true;
    });
    QTRY_VERIFY_WITH_TIMEOUT(answered, 10000);
    QVERIFY2(answer.contains(QLatin1String("did not show itself")), qPrintable(answer));
    QCOMPARE(frontends.active(), QStringLiteral("org.maia.b"));
    QTRY_COMPARE_WITH_TIMEOUT(frontends.phase(), Frontends::Running, 5000);
    // A frontend that is not installed
    answered = false;
    FrontendsConnection::instance()->switchTo(QStringLiteral("org.maia.gone"), this, [&](const QString &error) {
        answer = error;
        answered = true;
    });
    QTRY_VERIFY_WITH_TIMEOUT(answered, 5000);
    QVERIFY(!answer.isEmpty());
}

void TestFrontends::withoutTheService()
{
    FrontendsConnection nobody(m_dir.path() + QStringLiteral("/nobody.sock"));
    QString answer;
    bool answered = false;
    nobody.switchTo(QStringLiteral("org.maia.a"), this, [&](const QString &error) {
        answer = error;
        answered = true;
    });
    QTRY_VERIFY(answered);
    QVERIFY(!answer.isEmpty());
    QVERIFY(!nobody.isConnected());
    QVERIFY(nobody.state().frontends.isEmpty());
}

void TestFrontends::cleanupTestCase()
{
    m_service.terminate();
    QVERIFY(m_service.waitForFinished(15000));
}

int main(int argc, char **argv)
{
    if (argc > 2 && qstrcmp(argv[1], "--fake-shell") == 0)
        return fakeShell(argc, argv);
    QCoreApplication app(argc, argv);
    TestFrontends test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_frontends.moc"
