#pragma once

// AppsModel: the applications of the session, for a menu, a launcher's grid, its search, or a list
// to choose from ("Open with another application").
//
// Without a filter: sorted by name (AppCatalog). With one: the matches, best first (AppCatalog.h:
// name before generic name before keywords; among equal ones the shorter name, then by name).
// The ones not meant for menus (NoDisplay) only with showHidden; with mimeType, the ones that say
// they open it come first. onlyMatches: nothing while the filter is empty (search results).
//
// Made for views that must not stutter: a change (a key typed, an application installed) moves,
// inserts and removes only the rows that change, so a view keeps its delegates and their icons
// instead of building them all again; only a change of the whole order resets it. Filtering
// compares strings prepared once per change of the applications, in the connection's thread.

#include "AppsConnection.h"

#include <QAbstractListModel>
#include <QtQml/qqmlregistration.h>

#include <memory>

namespace MaiaApps {

class AppCatalog;

class AppsModel : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(QString filter READ filter WRITE setFilter NOTIFY filterChanged)
    Q_PROPERTY(bool onlyMatches READ onlyMatches WRITE setOnlyMatches NOTIFY filterChanged)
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
        KeywordsRole,
        MimeTypesRole,
        TerminalRole,
        NoDisplayRole,
        TakesFilesRole,
        OpensTypeRole, // says it opens mimeType
    };

    explicit AppsModel(QObject *parent = nullptr);
    ~AppsModel() override;

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    QString filter() const { return m_filter; }
    void setFilter(const QString &filter);
    bool onlyMatches() const { return m_onlyMatches; }
    void setOnlyMatches(bool only);
    bool showHidden() const { return m_showHidden; }
    void setShowHidden(bool show);
    QString mimeType() const { return m_mimeType; }
    void setMimeType(const QString &mimeType);
    int count() const { return int(m_rows.size()); }

    // The application of a row as a map ({} none)
    Q_INVOKABLE QVariantMap get(int row) const;
    // The row of an application (-1 not shown)
    Q_INVOKABLE int indexOf(const QString &id) const;

Q_SIGNALS:
    // After the rows follow the new filter
    void filterChanged();
    void countChanged();

protected:
    void rebuild();
    // The rows for the filter: indices of the catalog (FavoritesModel: the favourites')
    virtual QList<int> rows(const AppCatalog &catalog) const;

private:
    void apply(const std::shared_ptr<const AppCatalog> &catalog, const QList<int> &next);

    QString m_filter;
    bool m_onlyMatches = false;
    bool m_showHidden = false;
    QString m_mimeType;
    // The rows (copies: a view may read the old ones while the catalog changes) and where they
    // are in the catalog they came from
    QList<AppData> m_rows;
    QList<int> m_indices;
    std::shared_ptr<const AppCatalog> m_catalog;
};

} // namespace MaiaApps
