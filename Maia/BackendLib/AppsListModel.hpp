#pragma once

#include <QDir>
#include <QFile>
#include <QTextStream>
#include <QStringList>
#include <QDebug>
#include <QAbstractListModel>
#include <QList>

class KDesktopFile;
class KConfigGroup;


struct Application {
    QString name;
    QString exec;
    QString icon;
    QString id;

    bool operator==(const Application& other) const {
        return id == other.id;
    }
};



// The applications of the older frontends (Ubuntu 24.04, XPLuna: "appsListModel", their favourites
// by Exec). Lumen and Maia use the apps service (Maia.Apps) instead; the desktop entries are read
// here only when a frontend first asks for a row, so a shell of theirs never reads them.
class DesktopApplicationModel : public QAbstractListModel {
    Q_OBJECT
public:
    enum ApplicationRoles {
        NameRole = Qt::UserRole + 1,
        ExecRole,
        IconRole,
        IdRole
    };

    DesktopApplicationModel(QObject* parent = nullptr);
    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role = Qt::DisplayRole) const override;
    QHash<int, QByteArray> roleNames() const override;

    QString getExecById(const QString& appId) const;
    Application getApplicationById(const QString &appId) const;

private:
    // Reads the desktop entries the first time (before that, nobody has seen a row)
    const QList<Application> &applications() const;

    mutable QList<Application> apps;
    mutable bool loaded = false;
};



#include <QSortFilterProxyModel>
#include <QRegularExpression>

class FilterProxyModel : public QSortFilterProxyModel {
    Q_OBJECT
public:
    explicit FilterProxyModel(QObject *parent = nullptr) : QSortFilterProxyModel(parent) {}

protected:
    bool filterAcceptsRow(int sourceRow, const QModelIndex &sourceParent) const override {
        QModelIndex index = sourceModel()->index(sourceRow, 0, sourceParent);
        QString itemText = index.data(DesktopApplicationModel::NameRole).toString();

        // Use filterRegularExpression().pattern() as the pattern
        return itemText.contains(filterRegularExpression().pattern(), Qt::CaseInsensitive);// && (sourceRow > 1) && (sourceRow < 1000);
    }
};
