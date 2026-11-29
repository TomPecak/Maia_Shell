#pragma once

// AppCatalog: the applications of the session as one snapshot that never changes, built in the
// connection's thread when the service sends them (never in the GUI thread): sorted for people
// (QCollator in the session's language: "Ł" after "L", "App 9" before "App 10"), found by id at
// once, and with what a search compares already prepared, folded (lower case, no diacritics:
// "zolw" finds "Żółw"). A search over it compares prepared strings: nothing is read, split or
// allocated per application and keystroke.
//
// How well an application matches a search (rank(), 0 the best): every word typed must match
// something of it; each word counts by where it matched, in this order (a better place first):
//   the whole name, the start of the name, the start of a word of the name ("off" in
//   "LibreOffice Writer"), the start of the generic name or a word of it ("Text Editor"), the
//   program ("konsole" of org.kde.konsole.desktop), the start of a keyword, then the same inside
//   the name, the generic name, the id and a keyword, last the start of a word of the comment.
// The places of the words add up; among equal ranks the shorter name first (AppsModel).

#include "AppsConnection.h"

#include <QHash>
#include <QList>
#include <QStringList>

#include <memory>

namespace MaiaApps {

class AppCatalog
{
public:
    // Any thread
    static std::shared_ptr<const AppCatalog> build(QList<AppData> apps);
    static const std::shared_ptr<const AppCatalog> &empty();

    // Lower case, no diacritics ("Żółw" -> "zolw")
    static QString fold(const QString &text);

    // What the user typed, folded, in words (none: everything matches)
    struct Query {
        QStringList words;
        bool isEmpty() const { return words.isEmpty(); }
    };
    static Query query(const QString &text);

    // Sorted by name
    const QList<AppData> &apps() const { return m_apps; }
    int size() const { return int(m_apps.size()); }
    const AppData &at(int index) const { return m_apps.at(index); }
    // -1 unknown
    int indexOf(const QString &id) const { return m_index.value(id, -1); }
    const AppData *find(const QString &id) const;

    // How well the application at index matches: 0 the best (an empty query: 0), -1 not at all
    int rank(int index, const Query &query) const;

private:
    // Folded
    struct Keys {
        QString name;
        QStringList nameWords;
        QString genericName;
        QStringList genericWords;
        QString program;
        QString id;
        QStringList keywords;
        QStringList commentWords;
    };
    int rankWord(const Keys &keys, const QString &word) const;

    QList<AppData> m_apps;
    QList<Keys> m_keys;
    QHash<QString, int> m_index;
};

} // namespace MaiaApps
