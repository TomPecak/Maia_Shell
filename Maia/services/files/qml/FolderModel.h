#pragma once

// FolderModel: the content of a folder, of a search below it, or of the trash ("trash:"), for
// views. Sorted, filtered and with its selection, all here: a view only draws rows.
//
// Live: the service sends the entries in batches (the first one shown at once, the next ones
// gathered for at most 100 ms, so a big folder does not rebuild the view with every batch), then
// the changes, row by row, without a reset. No empty frame: when the path changes, the old rows
// stay until the new folder's first batch (or its end, for an empty one) replaces them in one
// reset; when nothing comes within 150 ms (a slow disk) the view is cleared and shows loading.
// contentPath / contentQuery say what the rows are of now; `stale` while they are the old ones.
//
// Rows are keyed by name in a folder, by path in a search, by trashId in the trash: the selection
// is kept by key, so it survives sorting and changes; removed entries leave it.
//
// Sorting: folders first (foldersFirst), then by sortRole, names "naturally" (file2 < file10).
//
//   FolderModel { id: folder; path: "/home/anna"; sortRole: FolderModel.Modified }
//   onClicked: folder.select(index, mouse.modifiers & Qt.ControlModifier ? FolderModel.Toggle
//                                  : mouse.modifiers & Qt.ShiftModifier ? FolderModel.Extend
//                                  : FolderModel.Replace)

#include "FileData.h"

#include <QAbstractListModel>
#include <QHash>
#include <QList>
#include <QSet>
#include <QTimer>
#include <QtQml/qqmlregistration.h>

namespace MaiaFiles {

class FolderModel : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT

    // An absolute path, "trash:", or "" (nothing)
    Q_PROPERTY(QString path READ path WRITE setPath NOTIFY pathChanged)
    // Not empty: the entries below `path` whose names contain it (not in the trash)
    Q_PROPERTY(QString query READ query WRITE setQuery NOTIFY queryChanged)
    Q_PROPERTY(SortRole sortRole READ sortRole WRITE setSortRole NOTIFY sortChanged)
    Q_PROPERTY(bool sortAscending READ sortAscending WRITE setSortAscending NOTIFY sortChanged)
    Q_PROPERTY(bool foldersFirst READ foldersFirst WRITE setFoldersFirst NOTIFY sortChanged)
    Q_PROPERTY(bool showHidden READ showHidden WRITE setShowHidden NOTIFY filterChanged)
    // Only entries whose names contain it (any case)
    Q_PROPERTY(QString nameFilter READ nameFilter WRITE setNameFilter NOTIFY filterChanged)

    Q_PROPERTY(int count READ count NOTIFY countChanged)
    // Entries left out because they are hidden (showHidden false)
    Q_PROPERTY(int hiddenCount READ hiddenCount NOTIFY countChanged)
    Q_PROPERTY(bool loading READ loading NOTIFY loadingChanged)
    // Why there is no content ("“x” does not exist or is not a folder"); "" when there is
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)
    Q_PROPERTY(QString contentPath READ contentPath NOTIFY contentChanged)
    Q_PROPERTY(QString contentQuery READ contentQuery NOTIFY contentChanged)
    Q_PROPERTY(bool isTrash READ isTrash NOTIFY contentChanged)
    // The rows are still those of the previous path (the new one is on its way)
    Q_PROPERTY(bool stale READ stale NOTIFY contentChanged)
    // Grows with every change of the rows (for bindings on get())
    Q_PROPERTY(int revision READ revision NOTIFY revisionChanged)

    Q_PROPERTY(int selectedCount READ selectedCount NOTIFY selectionChanged)
    // Bytes of the selected files (folders count 0)
    Q_PROPERTY(double selectedSize READ selectedSize NOTIFY selectionChanged)
    Q_PROPERTY(QStringList selectedPaths READ selectedPaths NOTIFY selectionChanged)
    // The row of the selection's anchor (Shift extends from it), -1 none
    Q_PROPERTY(int anchorRow READ anchorRow NOTIFY selectionChanged)

public:
    enum Role {
        NameRole = Qt::UserRole + 1,
        PathRole,
        IsDirRole,
        IsSymlinkRole,
        IsHiddenRole,
        SizeRole,
        ModifiedRole,
        MimeTypeRole,
        TypeNameRole,
        IconNameRole,
        GenericIconNameRole,
        LocationRole,
        CanWriteRole,
        IsExecutableRole,
        SymlinkTargetRole,
        TrashIdRole,
        OriginalPathRole,
        DeletedRole,
        SelectedRole,
    };

    enum SortRole { Name, Modified, Size, Type, Deleted };
    Q_ENUM(SortRole)

    enum SelectionMode {
        Replace,   // only this row (a click)
        Toggle,    // this row in or out (Ctrl)
        Extend,    // from the anchor to this row, only those (Shift)
        ExtendAdd, // from the anchor to this row, added (Ctrl+Shift)
    };
    Q_ENUM(SelectionMode)

    explicit FolderModel(QObject *parent = nullptr);
    ~FolderModel() override;

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    QString path() const { return m_path; }
    void setPath(const QString &path);
    QString query() const { return m_query; }
    void setQuery(const QString &query);
    SortRole sortRole() const { return m_sortRole; }
    void setSortRole(SortRole role);
    bool sortAscending() const { return m_sortAscending; }
    void setSortAscending(bool ascending);
    bool foldersFirst() const { return m_foldersFirst; }
    void setFoldersFirst(bool first);
    bool showHidden() const { return m_showHidden; }
    void setShowHidden(bool show);
    QString nameFilter() const { return m_nameFilter; }
    void setNameFilter(const QString &filter);

    int count() const { return int(m_rows.size()); }
    int hiddenCount() const { return m_hiddenCount; }
    bool loading() const { return m_loading; }
    QString error() const { return m_error; }
    QString contentPath() const { return m_contentPath; }
    QString contentQuery() const { return m_contentQuery; }
    bool isTrash() const { return m_contentPath == QLatin1String("trash:"); }
    bool stale() const { return m_replacing; }
    int revision() const { return m_revision; }

    int selectedCount() const { return int(m_selected.size()); }
    double selectedSize() const;
    QStringList selectedPaths() const;
    int anchorRow() const;

    // --- Rows ---
    Q_INVOKABLE QVariantMap get(int row) const;
    Q_INVOKABLE int indexOfName(const QString &name) const;
    Q_INVOKABLE int indexOfPath(const QString &path) const;
    Q_INVOKABLE void reload();

    // --- Selection ---
    Q_INVOKABLE void select(int row, MaiaFiles::FolderModel::SelectionMode mode = Replace);
    // Rows from…to (either order); add: to what is selected (Ctrl with a rubber band)
    Q_INVOKABLE void selectRange(int from, int to, bool add = false);
    Q_INVOKABLE void selectAll();
    Q_INVOKABLE void clearSelection();
    Q_INVOKABLE void invertSelection();
    // These paths (new copies, a new folder); the ones not here yet are selected when they come
    Q_INVOKABLE void selectPaths(const QStringList &paths);
    Q_INVOKABLE bool isSelected(int row) const;
    // The selected entries as maps, in the rows' order
    Q_INVOKABLE QVariantList selectedEntries() const;
    // In the trash: the selected items' ids (Files.restore, Files.purge)
    Q_INVOKABLE QStringList selectedTrashIds() const;

Q_SIGNALS:
    void pathChanged();
    void queryChanged();
    void sortChanged();
    void filterChanged();
    void countChanged();
    void loadingChanged();
    void errorChanged();
    void contentChanged();
    void revisionChanged();
    void selectionChanged();
    // Entries came while the folder was shown (a new folder, a copy): their rows
    void entriesAdded(const QStringList &paths);

private:
    enum class Kind { Nothing, Folder, Search, Trash };

    void subscribe();
    void handle(const DirectoryEvent &event);
    void flushPending();
    void replaceContent(const QList<FileEntry> &entries);
    void clearContent();
    void rebuild();
    void resort();
    void addOrUpdate(const QList<FileEntry> &entries);
    void removeKeys(const QStringList &keys);
    bool updateEntry(const FileEntry &entry);

    QString keyOf(const FileEntry &entry) const;
    bool visible(const FileEntry &entry) const;
    bool lessThan(const FileEntry &a, const FileEntry &b) const;
    int rowOf(const FileEntry &stored) const;
    int rowOfKey(const QString &key) const;
    int insertPosition(const FileEntry &entry) const;
    void countHidden();

    void setLoading(bool loading);
    void setError(const QString &error);
    void bumpRevision();
    // dataChanged of SelectedRole for these rows (or all, -1) and selectionChanged
    void selectionDone(int first = -1, int last = -1);
    void takePendingSelection(const FileEntry &entry);

    QString m_path;
    QString m_query;
    SortRole m_sortRole = Name;
    bool m_sortAscending = true;
    bool m_foldersFirst = true;
    bool m_showHidden = false;
    QString m_nameFilter;
    bool m_loading = false;
    QString m_error;

    Kind m_kind = Kind::Nothing;      // of what is subscribed
    Kind m_contentKind = Kind::Nothing; // of the rows
    QHash<QString, FileEntry> m_all;  // every entry, by key (hidden and filtered too)
    QList<FileEntry> m_rows;          // the rows: visible, sorted
    int m_hiddenCount = 0;
    QList<FileEntry> m_pending;       // batches of the first list not shown yet
    bool m_firstFlushDone = false;
    QTimer m_flushTimer;
    QString m_contentPath;
    QString m_contentQuery;
    bool m_replacing = false;
    QTimer m_staleTimer;

    QSet<QString> m_selected;         // keys
    QString m_anchor;                 // key
    QSet<QString> m_pendingSelection; // paths to select when they come

    quint64 m_subscription = 0;
    int m_revision = 0;
};

} // namespace MaiaFiles
