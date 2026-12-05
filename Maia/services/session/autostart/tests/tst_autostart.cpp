// Maia.Autostart against the real session service: a test session (fake compositor and shell)
// with autostart directories of its own. Checks what a settings page sees: the entries, a switch
// shown at once and never flickering back, adding and removing with JavaScript callbacks, changes
// written by another program, rows changed one by one (never a reset), and no service.

#include "Autostart.h"
#include "AutostartModel.h"

#include <QJSEngine>
#include <QProcess>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace MaiaAutostart;

namespace {

const char *compositorScript = R"(#!/bin/sh
READY="$1"
trap 'exit 0' TERM
WAYLAND_DISPLAY=wayland-test DISPLAY=:42 sh -c "$READY"
while :; do sleep 0.05; done
)";

const char *shellScript = R"(#!/bin/sh
trap 'exit 0' TERM
while :; do sleep 0.05; done
)";

void writeFile(const QString &path, const QByteArray &content)
{
    QFile file(path);
    QVERIFY(file.open(QIODevice::WriteOnly));
    file.write(content);
}

QByteArray entry(const QByteArray &name, const QByteArray &extra = {})
{
    return "[Desktop Entry]\nType=Application\nName=" + name + "\nExec=true\nIcon=icon-" + name.toLower() + "\n" + extra;
}

QStringList column(const AutostartModel &model, int role)
{
    QStringList out;
    for (int row = 0; row < model.rowCount(); ++row)
        out.append(model.index(row).data(role).toString());
    return out;
}

} // namespace

class TestAutostart : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase();
    void entriesAsASettingsPageSeesThem();
    void withoutTheService();
    void cleanupTestCase();

private:
    // /tmp, short: AF_UNIX paths are limited to about 108 bytes
    QTemporaryDir m_dir{QStringLiteral("/tmp/msa-XXXXXX")};
    QProcess m_service;
};

void TestAutostart::initTestCase()
{
    QVERIFY(m_dir.isValid());
    const QString dir = m_dir.path();
    writeFile(dir + QStringLiteral("/compositor.sh"), compositorScript);
    writeFile(dir + QStringLiteral("/shell.sh"), shellScript);
    writeFile(dir + QStringLiteral("/session.toml"),
              QStringLiteral("version = 1\n"
                             "[compositor.fake]\ncommand = [\"sh\", \"%1/compositor.sh\"]\nready = \"argument\"\n"
                             "[[process]]\nname = \"appMaiaServer\"\nkind = \"shell\"\n"
                             "command = [\"sh\", \"%1/shell.sh\"]\nrestart = \"always\"\n")
                  .arg(dir)
                  .toUtf8());
    for (const char *sub : {"/config/autostart", "/xdg/autostart", "/share/applications"})
        QVERIFY(QDir().mkpath(dir + QLatin1String(sub)));
    writeFile(dir + QStringLiteral("/config/autostart/mine.desktop"), entry("Mine"));
    writeFile(dir + QStringLiteral("/xdg/autostart/sys.desktop"), entry("System"));
    writeFile(dir + QStringLiteral("/xdg/autostart/gnome.desktop"), entry("Gnome", "OnlyShowIn=GNOME;\n"));
    writeFile(dir + QStringLiteral("/share/applications/org.example.app.desktop"), entry("App"));

    // Before the first use: the connection of the process reads it once
    const QString socket = dir + QStringLiteral("/a.sock");
    qputenv("MAIA_AUTOSTART_SOCKET", socket.toUtf8());

    // Nothing of the session this test runs in
    QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
    for (const QString &name : env.keys()) {
        if (name.startsWith(QLatin1String("MAIA_")))
            env.remove(name);
    }
    env.insert(QStringLiteral("MAIA_SESSION_MANIFEST"), dir + QStringLiteral("/session.toml"));
    env.insert(QStringLiteral("MAIA_SESSION_SOCKET"), dir + QStringLiteral("/s.sock"));
    env.insert(QStringLiteral("MAIA_AUTOSTART_SOCKET"), socket);
    env.insert(QStringLiteral("MAIA_SESSION_BACKEND"), QStringLiteral("fake"));
    // A test session: the entries are not started, only offered
    env.insert(QStringLiteral("MAIA_SESSION_TEST"), QStringLiteral("1"));
    env.insert(QStringLiteral("MAIA_VERSION"), QStringLiteral("0.0.test"));
    env.insert(QStringLiteral("XDG_CURRENT_DESKTOP"), QStringLiteral("Maia"));
    env.insert(QStringLiteral("XDG_CONFIG_HOME"), dir + QStringLiteral("/config"));
    env.insert(QStringLiteral("XDG_CONFIG_DIRS"), dir + QStringLiteral("/xdg"));
    env.insert(QStringLiteral("XDG_DATA_HOME"), dir + QStringLiteral("/share"));
    env.insert(QStringLiteral("XDG_DATA_DIRS"), dir + QStringLiteral("/nothing"));
    env.insert(QStringLiteral("DBUS_SESSION_BUS_ADDRESS"), QStringLiteral("unix:path=/nonexistent"));
    env.insert(QStringLiteral("DBUS_SYSTEM_BUS_ADDRESS"), QStringLiteral("unix:path=/nonexistent"));
    m_service.setProcessEnvironment(env);
    m_service.setProcessChannelMode(QProcess::ForwardedErrorChannel);
    m_service.start(QStringLiteral(MAIA_SESSION_SERVICE), {QStringLiteral("--compositor"), QStringLiteral("fake")});
    QVERIFY(m_service.waitForStarted());
}

void TestAutostart::entriesAsASettingsPageSeesThem()
{
    Autostart autostart;
    AutostartModel model;
    QSignalSpy resets(&model, &QAbstractItemModel::modelReset);

    QTRY_VERIFY_WITH_TIMEOUT(autostart.connected(), 10000);
    // The ones for this desktop, by name; the other desktop's on request
    QTRY_COMPARE_WITH_TIMEOUT(column(model, AutostartModel::IdRole), QStringList({QStringLiteral("mine.desktop"), QStringLiteral("sys.desktop")}), 5000);
    QCOMPARE(column(model, AutostartModel::NameRole), QStringList({QStringLiteral("Mine"), QStringLiteral("System")}));
    QCOMPARE(column(model, AutostartModel::OriginRole), QStringList({QStringLiteral("user"), QStringLiteral("system")}));
    QCOMPARE(column(model, AutostartModel::IconRole), QStringList({QStringLiteral("icon-mine"), QStringLiteral("icon-system")}));
    QVERIFY(model.index(0).data(AutostartModel::RemovableRole).toBool());
    QVERIFY(!model.index(1).data(AutostartModel::RemovableRole).toBool());
    QVERIFY(model.index(1).data(AutostartModel::ChangeableRole).toBool());
    QCOMPARE(model.count(), 2);
    QCOMPARE(autostart.ids().size(), 3);
    QCOMPARE(autostart.enabledIds(), QStringList({QStringLiteral("mine.desktop"), QStringLiteral("sys.desktop")}));
    {
        AutostartModel all;
        all.setShowOtherDesktops(true);
        QCOMPARE(column(all, AutostartModel::IdRole),
                 QStringList({QStringLiteral("gnome.desktop"), QStringLiteral("mine.desktop"), QStringLiteral("sys.desktop")}));
        QVERIFY(!all.get(0).value(QStringLiteral("appliesHere")).toBool());
    }
    {
        // Apart: the user's own is an application, the system's without an application of the
        // menus a background service
        AutostartModel apps;
        apps.setKind(AutostartModel::Applications);
        AutostartModel services;
        services.setKind(AutostartModel::BackgroundServices);
        QCOMPARE(column(apps, AutostartModel::IdRole), QStringList({QStringLiteral("mine.desktop")}));
        QCOMPARE(column(services, AutostartModel::IdRole), QStringList({QStringLiteral("sys.desktop")}));
        QVERIFY(services.index(0).data(AutostartModel::BackgroundRole).toBool());
        // An application added from the menus joins the applications
        QSignalSpy appsInserted(&apps, &QAbstractItemModel::rowsInserted);
        autostart.addApplication(QStringLiteral("org.example.app.desktop"));
        QTRY_COMPARE_WITH_TIMEOUT(column(apps, AutostartModel::IdRole),
                                  QStringList({QStringLiteral("org.example.app.desktop"), QStringLiteral("mine.desktop")}), 5000);
        QCOMPARE(appsInserted.count(), 1);
        QCOMPARE(services.count(), 1);
        autostart.remove(QStringLiteral("org.example.app.desktop"));
        QTRY_COMPARE_WITH_TIMEOUT(apps.count(), 1, 5000);
        QTRY_COMPARE_WITH_TIMEOUT(model.count(), 2, 5000);
    }

    // A switch: shown at once, before the service answers, and never back on while it does
    QList<bool> shown;
    connect(&model, &QAbstractItemModel::dataChanged, this, [&](const QModelIndex &from) {
        if (from.row() == model.indexOf(QStringLiteral("sys.desktop")))
            shown.append(from.data(AutostartModel::EnabledRole).toBool());
    });
    QJSEngine engine;
    engine.setObjectOwnership(&autostart, QJSEngine::CppOwnership);
    engine.globalObject().setProperty(QStringLiteral("autostart"), engine.newQObject(&autostart));
    QJSValue call = engine.evaluate(QStringLiteral("autostart.setEnabled('sys.desktop', false, function (error) { offError = error })"));
    QVERIFY2(!call.isError(), qPrintable(call.toString()));
    QCOMPARE(model.index(1).data(AutostartModel::EnabledRole).toBool(), false);
    QTRY_VERIFY_WITH_TIMEOUT(engine.globalObject().hasProperty(QStringLiteral("offError")), 5000);
    QCOMPARE(engine.globalObject().property(QStringLiteral("offError")).toString(), QString());
    // The service's list: the system's entry, changed by the user
    QTRY_COMPARE_WITH_TIMEOUT(model.index(1).data(AutostartModel::OriginRole).toString(), QStringLiteral("changed"), 5000);
    QVERIFY(!shown.isEmpty());
    QVERIFY2(!shown.contains(true), qPrintable(QStringLiteral("flickered: %1").arg(shown.size())));
    QFile copy(m_dir.path() + QStringLiteral("/config/autostart/sys.desktop"));
    QVERIFY(copy.open(QIODevice::ReadOnly));
    QVERIFY(copy.readAll().contains("Hidden=true"));
    QTRY_COMPARE_WITH_TIMEOUT(autostart.enabledIds(), QStringList({QStringLiteral("mine.desktop")}), 5000);

    // Two clicks before an answer: the last one stays
    autostart.setEnabled(QStringLiteral("sys.desktop"), true);
    autostart.setEnabled(QStringLiteral("sys.desktop"), false);
    autostart.setEnabled(QStringLiteral("sys.desktop"), true);
    QCOMPARE(model.index(1).data(AutostartModel::EnabledRole).toBool(), true);
    QTRY_COMPARE_WITH_TIMEOUT(autostart.enabledIds().size(), 2, 5000);
    QTest::qWait(300);
    QCOMPARE(model.index(1).data(AutostartModel::EnabledRole).toBool(), true);

    // An application added: one row inserted, in its place by name
    QSignalSpy inserted(&model, &QAbstractItemModel::rowsInserted);
    call = engine.evaluate(QStringLiteral("autostart.addApplication('org.example.app.desktop', function (error, id) { added = [error, id] })"));
    QVERIFY2(!call.isError(), qPrintable(call.toString()));
    QTRY_VERIFY_WITH_TIMEOUT(engine.globalObject().hasProperty(QStringLiteral("added")), 5000);
    QCOMPARE(engine.globalObject().property(QStringLiteral("added")).toVariant().toStringList(),
             QStringList({QString(), QStringLiteral("org.example.app.desktop")}));
    QTRY_COMPARE_WITH_TIMEOUT(model.indexOf(QStringLiteral("org.example.app.desktop")), 0, 5000);
    QCOMPARE(inserted.count(), 1);

    // Not installed; a system entry is only turned off
    call = engine.evaluate(QStringLiteral("autostart.addApplication('org.example.missing.desktop', function (error, id) { missing = error })"));
    QTRY_VERIFY_WITH_TIMEOUT(engine.globalObject().hasProperty(QStringLiteral("missing")), 5000);
    QVERIFY(!engine.globalObject().property(QStringLiteral("missing")).toString().isEmpty());
    call = engine.evaluate(QStringLiteral("autostart.remove('sys.desktop', function (error) { refused = error })"));
    QTRY_VERIFY_WITH_TIMEOUT(engine.globalObject().hasProperty(QStringLiteral("refused")), 5000);
    QVERIFY(!engine.globalObject().property(QStringLiteral("refused")).toString().isEmpty());

    // Removed: one row less
    QSignalSpy removed(&model, &QAbstractItemModel::rowsRemoved);
    autostart.remove(QStringLiteral("org.example.app.desktop"));
    QTRY_COMPARE_WITH_TIMEOUT(model.indexOf(QStringLiteral("org.example.app.desktop")), -1, 5000);
    QCOMPARE(removed.count(), 1);

    // Written by another program
    writeFile(m_dir.path() + QStringLiteral("/config/autostart/outside.desktop"), entry("Outside"));
    QTRY_COMPARE_WITH_TIMEOUT(model.indexOf(QStringLiteral("outside.desktop")), 1, 5000);
    QCOMPARE(column(model, AutostartModel::NameRole), QStringList({QStringLiteral("Mine"), QStringLiteral("Outside"), QStringLiteral("System")}));

    QCOMPARE(resets.count(), 0);
}

void TestAutostart::withoutTheService()
{
    Autostart autostart;
    AutostartModel model;
    QVERIFY(autostart.connected());
    m_service.terminate();
    QVERIFY(m_service.waitForFinished(10000));
    QTRY_VERIFY_WITH_TIMEOUT(!autostart.connected(), 5000);
    // The last list stays; a change fails at once, nothing shown changed
    QCOMPARE(model.count(), 3);
    QString error;
    AutostartConnection::instance()->setEnabled(QStringLiteral("mine.desktop"), false, this, [&](const QString &e) { error = e; });
    QCOMPARE(model.index(0).data(AutostartModel::EnabledRole).toBool(), true);
    QTRY_VERIFY_WITH_TIMEOUT(!error.isEmpty(), 1000);
}

void TestAutostart::cleanupTestCase()
{
    if (m_service.state() != QProcess::NotRunning) {
        m_service.kill();
        m_service.waitForFinished();
    }
}

QTEST_GUILESS_MAIN(TestAutostart)
#include "tst_autostart.moc"
