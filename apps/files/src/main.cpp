// maia-files-app [<folder>] [--view details|large|medium] [--search <text>] [--details]: Maia's file
// manager (see ../CMakeLists.txt and ../README.md). A second start opens a window in the running
// one.
//
// Development options: --screenshot <file.png> [--delay <ms>] saves the first window and exits
// (works offscreen); --dark / --light override the theme for that.

#include "FrontendModules.hpp"
#include "IconProvider.h"
#include "MaiaPaths.hpp"
#include "SingleInstance.h"

#include <KWindowSystem>

#include <QCommandLineParser>
#include <QDir>
#include <QFileInfo>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QTimer>
#include <QUrl>

namespace {

// The desktop face is drawn with the Lumen frontend's theme and components
QString frontendShell()
{
    const QString frontends = qEnvironmentVariable("MAIA_FRONTENDS_PATH", QStringLiteral(MAIA_FRONTENDS_DIR));
    const QString name = qEnvironmentVariable("MAIA_FILES_FRONTEND", QStringLiteral("Lumen"));
    return QDir(frontends).filePath(name + QStringLiteral("/shell/Main.qml"));
}

// A folder of the command line ("~/x", "file:///x", "x" relative to the working directory, "trash:")
QString folderOf(const QString &argument)
{
    if (argument.isEmpty() || argument == QLatin1String("trash:") || argument == QLatin1String("trash:/")
        || argument == QLatin1String("trash:///"))
        return argument.isEmpty() ? QString() : QStringLiteral("trash:");
    QString path = argument;
    if (path.startsWith(QLatin1String("file:")))
        path = QUrl(path).toLocalFile();
    else if (path == QLatin1String("~") || path.startsWith(QLatin1String("~/")))
        path = QDir::homePath() + path.mid(1);
    QFileInfo info(QDir::current(), path);
    // A file: its folder (the file selected is for later)
    return QDir::cleanPath(info.isFile() ? info.absolutePath() : info.absoluteFilePath());
}

} // namespace

int main(int argc, char *argv[])
{
    QGuiApplication app(argc, argv);
    // The names of the shell: the frontend's theme settings (light or dark, accent) are read from
    // the same file, ~/.config/maia/<version>/maia.conf
    MaiaPaths::setupApplicationNames();
    QGuiApplication::setApplicationDisplayName(QStringLiteral("Maia Files"));
    QGuiApplication::setDesktopFileName(QStringLiteral("org.maia.files"));

    QCommandLineParser parser;
    parser.addHelpOption();
    parser.addPositionalArgument(QStringLiteral("folder"), QStringLiteral("Folder to open (or trash:)."));
    const QCommandLineOption viewOption(QStringLiteral("view"), QStringLiteral("details, large or medium."), QStringLiteral("mode"));
    const QCommandLineOption searchOption(QStringLiteral("search"), QStringLiteral("Search in the folder."), QStringLiteral("text"));
    const QCommandLineOption detailsOption(QStringLiteral("details"), QStringLiteral("Show the details pane."));
    const QCommandLineOption screenshotOption(QStringLiteral("screenshot"), QStringLiteral("Save the window to a file and exit."),
                                              QStringLiteral("file"));
    const QCommandLineOption delayOption(QStringLiteral("delay"), QStringLiteral("Wait before the screenshot."), QStringLiteral("ms"),
                                         QStringLiteral("1500"));
    const QCommandLineOption darkOption(QStringLiteral("dark"), QStringLiteral("Dark theme."));
    const QCommandLineOption lightOption(QStringLiteral("light"), QStringLiteral("Light theme."));
    parser.addOptions({viewOption, searchOption, detailsOption, screenshotOption, delayOption, darkOption, lightOption});
    parser.process(app);
    const QString folder = folderOf(parser.positionalArguments().value(0));
    const bool screenshot = parser.isSet(screenshotOption);

    SingleInstance instance;
    if (!screenshot && !instance.claim(folder, qEnvironmentVariable("XDG_ACTIVATION_TOKEN")))
        return 0;

    QQuickStyle::setStyle(QStringLiteral("Basic"));
    QQmlApplicationEngine engine;
    // Last, after QML_IMPORT_PATH: a build's modules can be tried with an installed Maia
    engine.setImportPathList(engine.importPathList() << QStringLiteral(MAIA_QML_INSTALL_DIR));

    engine.addImageProvider(QStringLiteral("icon"), new IconProvider);

    FrontendModules frontendModules;
    if (!frontendModules.registerForFile(engine, frontendShell())) {
        qCritical() << "[Maia Files] no frontend at" << frontendShell() << "(MAIA_FRONTENDS_PATH, MAIA_FILES_FRONTEND)";
        return 1;
    }

    engine.setInitialProperties({
        {QStringLiteral("initialPath"), folder},
        {QStringLiteral("initialView"), parser.value(viewOption)},
        {QStringLiteral("initialSearch"), parser.value(searchOption)},
        {QStringLiteral("initialDetails"), parser.isSet(detailsOption)},
    });
    QObject::connect(&engine, &QQmlApplicationEngine::objectCreationFailed, &app, [] { QCoreApplication::exit(1); }, Qt::QueuedConnection);
    engine.loadFromModule("Maia.FilesApp", "Main");
    if (engine.rootObjects().isEmpty())
        return 1;
    QObject *root = engine.rootObjects().constFirst();
    if (parser.isSet(darkOption) || parser.isSet(lightOption)) {
        // The theme of the frontend (Lumen's Theme singleton) for this run only
        if (QObject *theme = engine.singletonInstance<QObject *>("LumenFrontend", "Theme"))
            QMetaObject::invokeMethod(theme, "setDark", Q_ARG(QVariant, parser.isSet(darkOption)));
    }

    QObject::connect(&instance, &SingleInstance::activationRequested, root, [root](const QString &folder, const QString &token) {
        // The second start's token lets the compositor bring the new window to the front
        if (!token.isEmpty())
            KWindowSystem::setCurrentXdgActivationToken(token);
        QMetaObject::invokeMethod(root, "activate", Q_ARG(QVariant, folder));
    });

    if (screenshot) {
        const int delay = parser.value(delayOption).toInt();
        QTimer::singleShot(delay, root, [root, file = parser.value(screenshotOption)] {
            const QVariantList windows = root->property("windows").toList();
            auto *window = windows.isEmpty() ? nullptr : qobject_cast<QQuickWindow *>(windows.constFirst().value<QObject *>());
            const bool saved = window && window->grabWindow().save(file);
            qInfo() << "[Maia Files] screenshot" << file << (saved ? "saved" : "FAILED");
            QCoreApplication::exit(saved ? 0 : 1);
        });
    }
    return app.exec();
}
