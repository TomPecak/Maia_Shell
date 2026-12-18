// Maia.Displays against the real displays service with its fake backend (a 15.6" laptop panel and a
// 27" 4K monitor). Checks what a shell sees (the screens, the primary one) and what the Displays
// page does: snapping, sizes and scales, apply then keep, apply then revert (by hand and when the
// time is up), and the arithmetic on its own.

#include "DisplayLayout.h"
#include "Displays.h"

#include <QProcess>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace MaiaDisplays;

namespace {
const QString Laptop = QStringLiteral("BOE 0x0A7C eDP-1");
const QString Monitor = QStringLiteral("Dell Inc. DELL U2725QE 29JM934");

int rowOf(const DisplayLayout &layout, const QString &id)
{
    for (int i = 0; i < layout.rowCount(); ++i) {
        if (layout.data(layout.index(i), DisplayLayout::IdRole).toString() == id)
            return i;
    }
    return -1;
}

QVariant value(const DisplayLayout &layout, const QString &id, int role)
{
    return layout.data(layout.index(rowOf(layout, id)), role);
}
} // namespace

class TestDisplays : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase();
    void snapping();
    void offeredScales_();
    void whatAShellSees();
    void editingALayout();
    void applyAndKeep();
    void applyAndRevert();
    void theTimeRunsOut();
    void cleanupTestCase();

private:
    // /tmp, short: AF_UNIX paths are limited to about 108 bytes
    QTemporaryDir m_dir{QStringLiteral("/tmp/mdq-XXXXXX")};
    QProcess m_service;
};

void TestDisplays::initTestCase()
{
    QVERIFY(m_dir.isValid());
    const QString socket = m_dir.path() + QStringLiteral("/d.sock");
    // Before the first object of the module: the connection reads it once
    qputenv("MAIA_DISPLAYS_SOCKET", socket.toUtf8());
    QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
    env.insert(QStringLiteral("MAIA_DISPLAYS_SOCKET"), socket);
    env.insert(QStringLiteral("MAIA_DISPLAYS_SETTINGS"), m_dir.path() + QStringLiteral("/maia-displays-service.json"));
    env.insert(QStringLiteral("MAIA_DISPLAYS_BACKEND"), QStringLiteral("fake"));
    m_service.setProcessEnvironment(env);
    m_service.setProcessChannelMode(QProcess::ForwardedErrorChannel);
    m_service.start(QStringLiteral(MAIA_DISPLAYS_SERVICE), {});
    QVERIFY(m_service.waitForStarted());
}

void TestDisplays::snapping()
{
    const QRect left(0, 0, 3072, 1728);
    // Dropped to the right with a gap: edge to edge, aligned to the top (close to it)
    QCOMPARE(snapped(QRect(3200, 40, 1920, 1080), {left}, 96), QPoint(3072, 0));
    // Dropped overlapping from below: below it, aligned to its left edge
    QCOMPARE(snapped(QRect(30, 1500, 1920, 1080), {left}, 96), QPoint(0, 1728));
    // Far from any edge to align with: stays where it slid, still touching
    QCOMPARE(snapped(QRect(3100, 600, 1920, 1080), {left}, 10), QPoint(3072, 600));
    // Never apart: clamped to touch (below its corner is the nearest such place)
    QCOMPARE(snapped(QRect(3100, 5000, 1920, 1080), {left}, 10), QPoint(3071, 1728));
    // Alone: the origin
    QCOMPARE(snapped(QRect(500, 500, 1920, 1080), {}, 10), QPoint(0, 0));
}

void TestDisplays::offeredScales_()
{
    QCOMPARE(offeredScales(1920, 1080), (QList<double>{1.0, 1.25, 1.5, 1.75}));
    // 4K at 300 % is still 1280 x 720; 1440p stops at 225 % (2.5 would be 576 high)
    QCOMPARE(offeredScales(3840, 2160).last(), 3.0);
    QCOMPARE(offeredScales(2560, 1440).last(), 2.25);
    QCOMPARE(offeredScales(1024, 600), QList<double>{1.0});
}

void TestDisplays::whatAShellSees()
{
    Displays displays;
    QTRY_VERIFY_WITH_TIMEOUT(displays.connected() && displays.available(), 10000);
    QVERIFY(displays.canConfigure());
    QCOMPARE(displays.backend(), QStringLiteral("fake"));
    // The default of a new set: the monitor primary
    QTRY_COMPARE(displays.primary(), Monitor);
    QCOMPARE(displays.primaryName(), QStringLiteral("DP-1"));
    QVERIFY(!displays.remembered());
    // Offscreen Qt has no screen named DP-1
    QCOMPARE(displays.screenFor(Monitor), nullptr);

    OutputsModel *outputs = displays.outputs();
    QCOMPARE(outputs->rowCount(), 2);
    // Left to right: the monitor at 0,0 at 1.5, the laptop at 3840 / 1.5
    const QModelIndex first = outputs->index(0);
    QCOMPARE(outputs->data(first, OutputsModel::IdRole).toString(), Monitor);
    QCOMPARE(outputs->data(first, OutputsModel::ScaleRole).toDouble(), 1.5);
    QVERIFY(outputs->data(first, OutputsModel::PrimaryRole).toBool());
    QCOMPARE(outputs->data(outputs->index(1), OutputsModel::XRole).toInt(), 2560);
    QCOMPARE(outputs->data(outputs->index(1), OutputsModel::BuiltInRole).toBool(), true);
}

void TestDisplays::editingALayout()
{
    DisplayLayout layout;
    QTRY_COMPARE(layout.rowCount(), 2);
    QVERIFY(!layout.dirty());
    QCOMPARE(layout.bounds(), QRect(0, 0, 2560 + 1920, 1440));
    const int laptop = rowOf(layout, Laptop);
    const int monitor = rowOf(layout, Monitor);
    QCOMPARE(layout.primaryRow(), monitor);

    // The laptop dragged to the left of the monitor: they swap, from 0,0
    layout.moveTo(laptop, -2000, 10);
    QVERIFY(layout.dirty());
    QCOMPARE(value(layout, Laptop, DisplayLayout::XRole).toInt(), 0);
    QCOMPARE(value(layout, Laptop, DisplayLayout::YRole).toInt(), 0);
    QCOMPARE(value(layout, Monitor, DisplayLayout::XRole).toInt(), 1920);

    // The monitor at 1440p: its size, the scales it offers, the refresh rates of the size
    const QVariantList sizes = value(layout, Monitor, DisplayLayout::SizesRole).toList();
    QCOMPARE(sizes.size(), 3);
    QCOMPARE(sizes.first().toMap().value(QStringLiteral("width")).toInt(), 3840);
    QVERIFY(sizes.first().toMap().value(QStringLiteral("preferred")).toBool());
    layout.setSize(monitor, 2560, 1440);
    QCOMPARE(value(layout, Monitor, DisplayLayout::WidthRole).toInt(), 2560);
    QCOMPARE(value(layout, Monitor, DisplayLayout::RefreshRole).toInt(), 59951);
    // Its scale kept: 2560 / 1.5
    QCOMPARE(value(layout, Monitor, DisplayLayout::LogicalWidthRole).toInt(), 1707);
    layout.setScale(monitor, 1.0);
    QCOMPARE(value(layout, Monitor, DisplayLayout::LogicalWidthRole).toInt(), 2560);

    // Rotated: width and height swap
    layout.setTransform(monitor, 1);
    QCOMPARE(value(layout, Monitor, DisplayLayout::LogicalWidthRole).toInt(), 1440);
    layout.setTransform(monitor, 0);

    // The primary screen off: the other one is primary; the last one on stays on
    layout.setEnabled(monitor, false);
    QCOMPARE(layout.primaryRow(), laptop);
    layout.setEnabled(laptop, false);
    QVERIFY(value(layout, Laptop, DisplayLayout::EnabledRole).toBool());
    layout.setEnabled(monitor, true);
    layout.setPrimary(monitor);
    QCOMPARE(layout.primaryRow(), monitor);

    layout.reset();
    QVERIFY(!layout.dirty());
}

void TestDisplays::applyAndKeep()
{
    Displays displays;
    DisplayLayout layout;
    QTRY_COMPARE(layout.rowCount(), 2);
    layout.moveTo(rowOf(layout, Laptop), -2000, 0);
    layout.setPrimary(rowOf(layout, Laptop));
    layout.apply();
    QVERIFY(layout.busy());
    QTRY_VERIFY(layout.confirming());
    QCOMPARE(layout.secondsLeft(), layout.confirmSeconds());
    // The service took it and remembers it
    QTRY_COMPARE(displays.primary(), Laptop);
    QVERIFY(displays.remembered());
    layout.keep();
    QVERIFY(!layout.confirming());
    QTRY_VERIFY(!layout.dirty());
    QCOMPARE(value(layout, Laptop, DisplayLayout::XRole).toInt(), 0);
}

void TestDisplays::applyAndRevert()
{
    Displays displays;
    DisplayLayout layout;
    QTRY_COMPARE(layout.rowCount(), 2);
    QTRY_COMPARE(displays.primary(), Laptop);
    layout.setScale(rowOf(layout, Laptop), 1.5);
    layout.apply();
    QTRY_VERIFY(layout.confirming());
    QTRY_COMPARE(value(layout, Laptop, DisplayLayout::ScaleRole).toDouble(), 1.5);
    layout.restore();
    QVERIFY(!layout.confirming());
    // The layout before comes back
    QTRY_COMPARE(value(layout, Laptop, DisplayLayout::ScaleRole).toDouble(), 1.0);
    QTRY_VERIFY(!layout.busy());
    QVERIFY(!layout.dirty());
}

void TestDisplays::theTimeRunsOut()
{
    DisplayLayout layout;
    QTRY_COMPARE(layout.rowCount(), 2);
    layout.setScale(rowOf(layout, Laptop), 1.25);
    layout.apply();
    QTRY_VERIFY(layout.confirming());
    QSignalSpy ticks(&layout, &DisplayLayout::secondsLeftChanged);
    // Nobody answers: it reverts by itself after confirmSeconds
    QTRY_VERIFY_WITH_TIMEOUT(!layout.confirming(), (layout.confirmSeconds() + 3) * 1000);
    QVERIFY(ticks.count() >= layout.confirmSeconds() - 1);
    QTRY_COMPARE(value(layout, Laptop, DisplayLayout::ScaleRole).toDouble(), 1.0);
}

void TestDisplays::cleanupTestCase()
{
    if (m_service.state() != QProcess::NotRunning) {
        m_service.terminate();
        m_service.waitForFinished(3000);
    }
}

QTEST_MAIN(TestDisplays)
#include "tst_displays.moc"
