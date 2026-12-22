#include "FrontendLoader.hpp"

#include <QDBusConnectionInterface>
#include <QFileInfo>

static bool verifyRunningUnderCompositor();

FrontendLoader::FrontendLoader(QObject *parent, QGuiApplication *app, int swapIntervalOption)
    : QObject(parent)
    , m_qmlGui(this, app, swapIntervalOption)
{
}

FrontendLoader::~FrontendLoader() = default;

bool FrontendLoader::start()
{
    const QString frontend = qEnvironmentVariable("MAIA_FRONTEND");
    const QString entry = qEnvironmentVariable("MAIA_FRONTEND_ENTRY");
    if (entry.isEmpty() || !QFileInfo(entry).isFile()) {
        qCritical().noquote() << "[STARTUP ERROR] no frontend to show: MAIA_FRONTEND_ENTRY" << (entry.isEmpty() ? QStringLiteral("is not set") : entry + QStringLiteral(" is not a file"))
                              << "(maia-session-service sets it for the shell it starts; by hand: the QML file of a frontend's shell,"
                                 " e.g. <prefix>/frontends/Lumen/shell/Main.qml, and MAIA_FRONTEND its id)";
        return false;
    }
    qInfo().noquote() << "[STARTUP INFO] frontend" << frontend << entry;
    //Maia does not start the compositor: the session service starts it and then the shell
    verifyRunningUnderCompositor();

    m_qmlGui.initQmlEngine();
    if (!m_qmlGui.load(entry))
        return false;
    m_firstFrame.watch(m_qmlGui.qmlEngine());
    return true;
}

void FrontendLoader::uninit()
{
    m_qmlGui.deleteQmlEngineRootObjects();
}

bool verifyRunningUnderCompositor()
{
    // Maia does not start the compositor: maia-session-service starts it, then the shell. Maia runs
    // as a native Wayland client (-platform wayland), WAYLAND_DISPLAY comes from the compositor.
    // MAIA_COMPOSITOR (set by the session service): kwin or wayfire; unset means KWin.
    bool ok = true;
    const QString compositor = qEnvironmentVariable("MAIA_COMPOSITOR", QStringLiteral("kwin"));

    if (qEnvironmentVariableIsEmpty("WAYLAND_DISPLAY")) {
        qDebug() << "[STARTUP ERROR] WAYLAND_DISPLAY is not set. Maia must be started by its session "
                    "(run_maia_kwin.sh, run_maia_wayfire.sh or run_maia_nested_wayland.sh).";
        ok = false;
    }

    QDBusConnectionInterface *busInterface = QDBusConnection::sessionBus().interface();
    if (compositor == QLatin1String("kwin")
        && (!busInterface || !busInterface->isServiceRegistered(QStringLiteral("org.kde.KWin")))) {
        qDebug() << "[STARTUP ERROR] KWin D-Bus service 'org.kde.KWin' is not registered on the session bus. "
                    "KWin effects will not work.";
        ok = false;
    }

    if (ok) {
        qDebug() << "[STARTUP INFO] Running under" << compositor << ", WAYLAND_DISPLAY="
                 << qgetenv("WAYLAND_DISPLAY") << " platform=" << QGuiApplication::platformName();
    }

    return ok;
}
