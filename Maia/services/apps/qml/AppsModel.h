#pragma once

// AppsModel: the applications of the session, sorted by name, for a list to choose from ("Open
// with another application", a menu). Filtered by text (name, generic name, keywords, id); the
// ones not meant for menus (NoDisplay) only with showHidden; with mimeType, the ones that say they
// open it come first.

#include "AppsConnection.h"

#include <QAbstractListModel>
#include <QtQml/qqmlregistration.h>

namespace MaiaApps {

class AppsModel : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(QString filter READ filter WRITE setFilter NOTIFY filterChanged)
    Q_PROPERTY(bool showHidden READ showHidden WRITE setShowHidden NOTIFY filterChanged)
    Q_PROPERTY(QString mimeType READ mimeType WRITE setMimeType NOTIFY filterChanged)
    Q_PROPERTY(int count READ count NOTIFY countChanged)

public:
    enum Role {
        IdRole = Qt::UserRole + 1,
        NameRole,
        GenericNameRole,
        CommentRole,
        IconRole,
        CategoriesRole,
        MimeTypesRole,
        TerminalRole,
        NoDisplayRole,
        TakesFilesRole,
        OpensTypeRole, // says it opens mimeType
    };

    explicit AppsModel(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    QString filter() const { return m_filter; }
    void setFilter(const QString &filter);
    bool showHidden() const { return m_showHidden; }
    void setShowHidden(bool show);
    QString mimeType() const { return m_mimeType; }
    void setMimeType(const QString &mimeType);
    int count() const { return int(m_rows.size()); }

    Q_INVOKABLE QVariantMap get(int row) const;

Q_SIGNALS:
    void filterChanged();
    void countChanged();

private:
    void rebuild();
    bool matches(const AppData &app) const;

    QString m_filter;
    bool m_showHidden = false;
    QString m_mimeType;
    QList<AppData> m_rows;
};

} // namespace MaiaApps
