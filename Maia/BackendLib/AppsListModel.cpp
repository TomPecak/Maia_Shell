#include "AppsListModel.hpp"
#include <algorithm>

#include <KDesktopFile>
#include <KConfigGroup>

Application parseDesktopFile(const QString& filePath);
bool compareApplications(const Application &a, const Application &b);
QDebug operator<<(QDebug debug, const Application &app);
QList<Application> getApplications();

QDebug operator<<(QDebug debug, const Application &app) {
    QDebugStateSaver saver(debug);
    debug.nospace() << "Application(Name: " << app.name
                    << ", Exec: " << app.exec
                    << ", Icon: " << app.icon << ")";
    return debug;
}

Application parseDesktopFile(const QString& filePath) {
    KDesktopFile desktopFile(filePath);

    if (!desktopFile.hasApplicationType()) {
        return {};
    }

    Application app;
    KConfigGroup desktopGroup = desktopFile.desktopGroup();

    if(!desktopFile.noDisplay()){
        app.name = desktopGroup.readEntry("Name", QString());
        app.exec = desktopGroup.readEntry("Exec", QString());
        app.id = app.exec; //We are using exec as the ID, but is this a good solution?
        //app.icon = desktopGroup.readEntry("Icon", QString());
        app.icon = desktopFile.readIcon();
    }

    return app;
}

bool compareApplications(const Application &a, const Application &b) {
    return a.name.toLower() < b.name.toLower();
}

QList<Application> getApplications() {
    QList<Application> apps;

#warning "Zmierzyć czas ładowania aplikacji, bo zmianie wczytywania menu za pomoca bibliotek KDE znaczaco wydłużł sie czas ładowania aplikacji"

   QString xdgDataDirs = QString::fromUtf8(qgetenv("XDG_DATA_DIRS"));
    if (xdgDataDirs.isEmpty()) {
        xdgDataDirs = QStringLiteral("/usr/local/share:/usr/share");
    }

    // Używamy u':' (znak w UTF-16) lub QStringLiteral(":")
    QStringList desktopDirs = xdgDataDirs.split(u':', Qt::SkipEmptyParts);
    desktopDirs.append(QDir::homePath() + QStringLiteral("/.local/share/applications/"));

    for (const QString& dir : desktopDirs) {
        QDir applicationDir(dir + QStringLiteral("/applications"));
        if (!applicationDir.exists()) {
            continue;
        }

        QStringList desktopFiles = applicationDir.entryList({QStringLiteral("*.desktop")}, QDir::Files);
        for (const QString& fileName : desktopFiles) {
            QString filePath = applicationDir.filePath(fileName);
            Application app = parseDesktopFile(filePath);
            if (!app.name.isEmpty() && !apps.contains(app)) {
                apps.append(app);
            }
        }
    }

    std::sort(apps.begin(), apps.end(), compareApplications);
    return apps;
}

DesktopApplicationModel::DesktopApplicationModel(QObject *parent) : QAbstractListModel(parent) {
}

const QList<Application> &DesktopApplicationModel::applications() const {
    if (!loaded) {
        loaded = true;
        qInfo() << "[Backend] reading the desktop entries for appsListModel";
        apps = getApplications();
    }
    return apps;
}

int DesktopApplicationModel::rowCount(const QModelIndex &parent) const {
    Q_UNUSED(parent);
    return applications().size();
}

QVariant DesktopApplicationModel::data(const QModelIndex &index, int role) const {
    const QList<Application> &apps = applications();
    if (index.row() < 0 || index.row() >= apps.size()){
        return QVariant();
    }

    const Application &app = apps[index.row()];
    if (role == NameRole){
        return app.name;
    }
    else if (role == ExecRole){
        return app.exec;
    }
    else if (role == IconRole){
        return app.icon;
    }
    else if (role == IdRole){
        return app.id;
    }
    return QVariant();
}

QHash<int, QByteArray> DesktopApplicationModel::roleNames() const {
    QHash<int, QByteArray> roles;
    roles[NameRole] = "name";
    roles[ExecRole] = "exec";
    roles[IconRole] = "icon";
    roles[IdRole] = "id";
    return roles;
}

QString DesktopApplicationModel::getExecById(const QString &appId) const {
    for (const Application& app : applications()) {
        if (app.id == appId) {
            return app.exec;
        }
    }
    return QString(u"");
}

Application DesktopApplicationModel::getApplicationById(const QString &appId) const
{
    for (const Application &app : applications()) {
        if (app.id == appId) {
            return app;
        }
    }
    return {};
}
