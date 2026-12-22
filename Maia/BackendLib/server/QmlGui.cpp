#include "QmlGui.hpp"

#include <QQmlContext>
#include <QSurface>

#include <IconThemeProvider.hpp>
#include <ShellIconTheme.hpp>

#include "../maia_version.h"

QmlGui::QmlGui(QObject *parent, QGuiApplication *app, int swapIntervalOption)
    : QObject(parent)
    , m_app(app)
    , m_swapIntervalOption(swapIntervalOption)
    , backend(QString::fromUtf8(qgetenv("HOME")))
{}

void QmlGui::initQmlEngine()
{
    //READ ENVIROMENT VARIABLES
    QString homePath = QString::fromUtf8(qgetenv("HOME"));

    //INIT SURFACE
    //QSurfaceFormat surfaceFormat = QQuick3D::idealSurfaceFormat();
    QSurfaceFormat surfaceFormat = QSurfaceFormat::defaultFormat();
    surfaceFormat.setSwapBehavior(QSurfaceFormat::DoubleBuffer);
    surfaceFormat.setSwapInterval(m_swapIntervalOption);
    QSurfaceFormat::setDefaultFormat(surfaceFormat);

    // Installed QML modules of Maia (Maia.Windows, ...), loaded at run time. Last, after
    // QML_IMPORT_PATH: a build's modules can be tried with an installed Maia
    engine.setImportPathList(engine.importPathList() << QStringLiteral(MAIA_QML_INSTALL_DIR));

    // Icons: the shell's theme, and image://icontheme (the applications come from Maia.Apps)
    useShellIconTheme();
    // The engine takes ownership of image providers and deletes them in its destructor
    engine.addImageProvider(QStringLiteral("icontheme"), new IconThemeProvider());

    //INIT QML ENGINE CONTEXT PROPERTIES

    engine.rootContext()->setContextProperty(QStringLiteral("HOME"), homePath);

    engine.rootContext()->setContextProperty(QStringLiteral("backend"), &backend);

    QObject::connect(
        &engine,
        &QQmlApplicationEngine::objectCreationFailed,
        m_app,
        []() {
            QCoreApplication::exit(-1);
        },
        Qt::QueuedConnection);
}

// At the end of the process (SIGTERM from the session service): the frontend's objects go before
// the engine
void QmlGui::deleteQmlEngineRootObjects()
{
    for (QObject *rootObject : engine.rootObjects())
        rootObject->deleteLater();
}

bool QmlGui::load(const QString &filePath)
{
    qDebug() << "[ INFO ]" << __PRETTY_FUNCTION__ << " filePath=" << filePath;
    frontendModules.registerForFile(engine, filePath);
    engine.load(filePath);
    return !engine.rootObjects().isEmpty();
}
