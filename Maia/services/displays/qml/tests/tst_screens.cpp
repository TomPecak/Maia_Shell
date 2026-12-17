// Windows on screens: ScreenPlacement (a layer-shell window kept on a screen, moved when it changes,
// back after its screen went) and ScreensModel (a row per screen, one at a time).
//
// - Offscreen with three screens (three-screens.json): the decisions, and the attached property
//   from QML.
// - Wayland (with-headless-wayfire.sh: Wayfire headless, one output; $_WAYFIRE_SOCKET its IPC): a
//   real layer surface moved to an output plugged in through the IPC, then that output unplugged
//   (the compositor takes the surface away) and the window placed back on the first one.

#include "ScreenPlacement.h"
#include "ScreensModel.h"

#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalSocket>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickWindow>
#include <QSignalSpy>
#include <QTest>
#include <QtEndian>

using namespace MaiaDisplays;

namespace {

bool onWayland()
{
    return QGuiApplication::platformName().startsWith(QLatin1String("wayland"));
}

QScreen *screenNamed(const QString &name)
{
    for (QScreen *screen : QGuiApplication::screens()) {
        if (screen->name() == name)
            return screen;
    }
    return nullptr;
}

// A layer-shell window from QML, placed on `screen` (null: not placed)
QQuickWindow *layerWindow(QQmlEngine &engine, QScreen *screen)
{
    QQmlComponent component(&engine);
    component.setData(R"(
        import QtQuick
        import org.kde.layershell 1.0 as LayerShell
        import Maia.Displays
        Window {
            property var target: null
            width: 200; height: 100; color: "red"
            LayerShell.Window.scope: "maia-test"
            LayerShell.Window.layer: LayerShell.Window.LayerTop
            LayerShell.Window.anchors: LayerShell.Window.AnchorTop
            LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone
            ScreenPlacement.screen: target
        }
    )",
                      QUrl());
    auto *window = qobject_cast<QQuickWindow *>(component.createWithInitialProperties({{QStringLiteral("target"), QVariant::fromValue(screen)}}));
    if (!window)
        qWarning() << component.errors();
    return window;
}

ScreenPlacement *placementOf(QWindow *window)
{
    return window->findChild<ScreenPlacement *>();
}

// Wayfire's IPC: a 4-byte little-endian length, then JSON
QJsonObject wayfire(const QString &method, const QJsonObject &data = {})
{
    QLocalSocket socket;
    socket.connectToServer(qEnvironmentVariable("_WAYFIRE_SOCKET"));
    if (!socket.waitForConnected(3000))
        return {{QStringLiteral("error"), QStringLiteral("no Wayfire IPC")}};
    const QByteArray body = QJsonDocument(QJsonObject{{QStringLiteral("method"), method}, {QStringLiteral("data"), data}}).toJson(QJsonDocument::Compact);
    const quint32 length = qToLittleEndian(quint32(body.size()));
    socket.write(reinterpret_cast<const char *>(&length), 4);
    socket.write(body);
    socket.waitForBytesWritten(3000);
    QByteArray answer;
    while (answer.size() < 4 && socket.waitForReadyRead(3000))
        answer += socket.readAll();
    const quint32 size = qFromLittleEndian<quint32>(answer.constData());
    while (answer.size() < qsizetype(4 + size) && socket.waitForReadyRead(3000))
        answer += socket.readAll();
    return QJsonDocument::fromJson(answer.mid(4, size)).object();
}

} // namespace

class TestScreens : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase();
    // Offscreen
    void aWindowIsPlacedBeforeItIsShown();
    void aShownWindowMoves();
    void itWaitsWhenItsScreenGoes();
    void theModelHasARowPerScreen();
    // Wayland
    void aSurfaceMovesToAnOutputPluggedIn();

private:
    QQmlEngine m_engine;
};

void TestScreens::initTestCase()
{
    m_engine.addImportPath(QStringLiteral(MAIA_QML_BUILD_DIR));
}

void TestScreens::aWindowIsPlacedBeforeItIsShown()
{
    if (onWayland())
        QSKIP("offscreen");
    QScreen *dell = screenNamed(QStringLiteral("DP-1"));
    QVERIFY(dell);
    std::unique_ptr<QQuickWindow> window(layerWindow(m_engine, dell));
    QVERIFY(window);
    ScreenPlacement *placement = placementOf(window.get());
    QVERIFY(placement);
    // Told before it is shown: shown there, nothing made again
    QCOMPARE(window->screen(), dell);
    QCOMPARE(placement->windowScreen(), dell);
    window->show();
    QCOMPARE(placement->surfaceScreen(), dell);
    QCOMPARE(placement->moves(), 0);
}

void TestScreens::aShownWindowMoves()
{
    if (onWayland())
        QSKIP("offscreen");
    std::unique_ptr<QQuickWindow> window(layerWindow(m_engine, nullptr));
    window->show();
    ScreenPlacement *placement = placementOf(window.get());
    // Two screens other than the one its surface was made on (Qt's choice when it was shown)
    QVERIFY(placement->surfaceScreen());
    QList<QScreen *> others = QGuiApplication::screens();
    others.removeAll(placement->surfaceScreen());
    QScreen *dell = others.at(0);
    QScreen *laptop = others.at(1);
    QSignalSpy shown(window.get(), &QWindow::visibleChanged);

    window->setProperty("target", QVariant::fromValue(dell));
    // Hidden and shown again: a new surface there
    QCOMPARE(placement->moves(), 1);
    QCOMPARE(shown.count(), 2);
    QVERIFY(window->isVisible());
    QCOMPARE(window->screen(), dell);
    QCOMPARE(placement->surfaceScreen(), dell);
    // The same screen again: nothing
    window->setProperty("target", QVariant::fromValue(dell));
    QCOMPARE(placement->moves(), 1);
    // Null: it stays where it is
    window->setProperty("target", QVariant::fromValue<QScreen *>(nullptr));
    QCOMPARE(placement->moves(), 1);
    QCOMPARE(placement->surfaceScreen(), dell);
    window->setProperty("target", QVariant::fromValue(laptop));
    QCOMPARE(placement->moves(), 2);
    QCOMPARE(window->screen(), laptop);

    // Hidden: told, made there when shown
    window->hide();
    window->setProperty("target", QVariant::fromValue(dell));
    QCOMPARE(placement->moves(), 2);
    window->show();
    QCOMPARE(placement->surfaceScreen(), dell);
}

void TestScreens::itWaitsWhenItsScreenGoes()
{
    if (onWayland())
        QSKIP("offscreen");
    QScreen *tv = screenNamed(QStringLiteral("HDMI-A-1"));
    QScreen *laptop = screenNamed(QStringLiteral("eDP-1"));
    std::unique_ptr<QQuickWindow> window(layerWindow(m_engine, tv));
    window->show();
    ScreenPlacement *placement = placementOf(window.get());
    QCOMPARE(placement->surfaceScreen(), tv);

    // Its screen goes (as Qt tells it, the screen still there): no surface, still shown, waiting
    // for a screen that exists
    Q_EMIT qGuiApp->screenRemoved(tv);
    QVERIFY(window->isVisible());
    QCOMPARE(placement->surfaceScreen(), nullptr);
    QCOMPARE(placement->moves(), 0);
    // The shell gives it the new primary screen: back
    window->setProperty("target", QVariant::fromValue(laptop));
    QCOMPARE(placement->moves(), 1);
    QCOMPARE(placement->surfaceScreen(), laptop);
}

void TestScreens::theModelHasARowPerScreen()
{
    if (onWayland())
        QSKIP("offscreen");
    ScreensModel model;
    // Qt's screens, in Qt's order
    const QList<QScreen *> screens = QGuiApplication::screens();
    auto names = [&model] {
        QStringList list;
        for (int row = 0; row < model.rowCount(); ++row)
            list << model.data(model.index(row), ScreensModel::NameRole).toString();
        return list;
    };
    QCOMPARE(model.rowCount(), 3);
    QCOMPARE(model.data(model.index(1), ScreensModel::ScreenRole).value<QScreen *>(), screens.at(1));
    QCOMPARE(model.roleNames().value(ScreensModel::ScreenRole), QByteArray("screen"));

    QSignalSpy removed(&model, &QAbstractItemModel::rowsRemoved);
    QSignalSpy inserted(&model, &QAbstractItemModel::rowsInserted);
    QSignalSpy reset(&model, &QAbstractItemModel::modelReset);
    // The primary screen left out: one row less, the others stay (their windows too)
    model.setExcept(screens.at(1));
    QCOMPARE(model.rowCount(), 2);
    QCOMPARE(removed.count(), 1);
    QCOMPARE(names(), (QStringList{screens.at(0)->name(), screens.at(2)->name()}));
    // Another primary screen: one row each way, in Qt's order
    model.setExcept(screens.at(0));
    QCOMPARE(removed.count(), 2);
    QCOMPARE(inserted.count(), 1);
    QCOMPARE(names(), (QStringList{screens.at(1)->name(), screens.at(2)->name()}));
    model.setExcept(nullptr);
    QCOMPARE(model.rowCount(), 3);
    QCOMPARE(reset.count(), 0);

    // A screen unplugged
    Q_EMIT qGuiApp->screenRemoved(screenNamed(QStringLiteral("HDMI-A-1")));
    QCOMPARE(model.rowCount(), 2);
}

void TestScreens::aSurfaceMovesToAnOutputPluggedIn()
{
    if (!onWayland())
        QSKIP("Wayland only (with-headless-wayfire.sh)");
    QCOMPARE(QGuiApplication::screens().size(), 1);
    QScreen *first = QGuiApplication::screens().constFirst();
    ScreensModel model;
    QCOMPARE(model.rowCount(), 1);

    std::unique_ptr<QQuickWindow> window(layerWindow(m_engine, first));
    window->show();
    QTRY_VERIFY(window->isExposed());
    ScreenPlacement *placement = placementOf(window.get());

    // A monitor plugged in
    QSignalSpy added(qGuiApp, &QGuiApplication::screenAdded);
    QVERIFY(!wayfire(QStringLiteral("wayfire/create-headless-output"), {{QStringLiteral("width"), 1280}, {QStringLiteral("height"), 720}}).contains(QStringLiteral("error")));
    QTRY_COMPARE(added.count(), 1);
    QScreen *second = added.at(0).at(0).value<QScreen *>();
    QTRY_COMPARE(model.rowCount(), 2);

    // Placed there: the compositor puts the new surface on that output (wl_surface.enter)
    QSignalSpy frames(window.get(), &QQuickWindow::frameSwapped);
    window->setProperty("target", QVariant::fromValue(second));
    QCOMPARE(placement->moves(), 1);
    QTRY_COMPARE(window->screen(), second);
    QTRY_VERIFY(frames.count() > 0);
    QVERIFY(window->isVisible());

    // Unplugged: the compositor takes the surface away, the window is not closed
    const QString name = second->name();
    QSignalSpy removed(qGuiApp, &QGuiApplication::screenRemoved);
    QVERIFY(!wayfire(QStringLiteral("wayfire/destroy-headless-output"), {{QStringLiteral("output"), name}}).contains(QStringLiteral("error")));
    QTRY_COMPARE(removed.count(), 1);
    QTRY_COMPARE(model.rowCount(), 1);
    QVERIFY(window->isVisible());
    QCOMPARE(placement->surfaceScreen(), nullptr);

    // Back on the first output, drawing again
    frames.clear();
    window->setProperty("target", QVariant::fromValue(first));
    QTRY_COMPARE(window->screen(), first);
    QTRY_VERIFY(frames.count() > 0);
    QCOMPARE(placement->surfaceScreen(), first);
}

QTEST_MAIN(TestScreens)
#include "tst_screens.moc"
