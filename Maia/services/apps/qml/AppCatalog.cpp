#include "AppCatalog.h"

#include <QCollator>
#include <QLocale>

#include <algorithm>

namespace MaiaApps {

namespace {

// Where a word of a search matched (AppCatalog.h), a better place first
enum Place {
    WholeName,
    NameStart,
    NameWordStart,
    GenericStart,
    ProgramStart,
    KeywordStart,
    InName,
    InGeneric,
    InId,
    InKeyword,
    CommentWordStart,
};

// Words as people see them: split at what is not a letter or digit, and where a lower-case letter
// is followed by an upper-case one ("LibreOffice" -> "Libre", "Office"); folded
QStringList words(const QString &text)
{
    QStringList out;
    QString word;
    QChar previous;
    for (const QChar c : text) {
        const bool part = c.isLetterOrNumber() || c.category() == QChar::Mark_NonSpacing;
        if (!part || (previous.isLower() && c.isUpper())) {
            if (!word.isEmpty())
                out.append(AppCatalog::fold(word));
            word.clear();
        }
        if (part)
            word.append(c);
        previous = c;
    }
    if (!word.isEmpty())
        out.append(AppCatalog::fold(word));
    return out;
}

bool anyStartsWith(const QStringList &list, const QString &word)
{
    return std::any_of(list.cbegin(), list.cend(), [&word](const QString &item) { return item.startsWith(word); });
}

bool anyContains(const QStringList &list, const QString &word)
{
    return std::any_of(list.cbegin(), list.cend(), [&word](const QString &item) { return item.contains(word); });
}

// "org.kde.konsole.desktop" -> "konsole"
QString programOf(const QString &id)
{
    QString stem = id;
    if (stem.endsWith(QLatin1String(".desktop")))
        stem.chop(8);
    return stem.section(QLatin1Char('.'), -1);
}

} // namespace

QString AppCatalog::fold(const QString &text)
{
    const QString decomposed = text.normalized(QString::NormalizationForm_KD);
    QString out;
    out.reserve(decomposed.size());
    for (const QChar c : decomposed) {
        if (c.category() == QChar::Mark_NonSpacing)
            continue;
        // Letters with no decomposition into a base letter and a mark
        switch (c.unicode()) {
        case u'ł':
        case u'Ł':
            out.append(u'l');
            continue;
        case u'đ':
        case u'Đ':
            out.append(u'd');
            continue;
        case u'ø':
        case u'Ø':
            out.append(u'o');
            continue;
        case u'ß':
            out.append(QLatin1String("ss"));
            continue;
        case u'æ':
        case u'Æ':
            out.append(QLatin1String("ae"));
            continue;
        case u'œ':
        case u'Œ':
            out.append(QLatin1String("oe"));
            continue;
        default:
            out.append(c.toCaseFolded());
        }
    }
    return out;
}

AppCatalog::Query AppCatalog::query(const QString &text)
{
    return Query{words(text)};
}

const std::shared_ptr<const AppCatalog> &AppCatalog::empty()
{
    static const std::shared_ptr<const AppCatalog> catalog = build({});
    return catalog;
}

std::shared_ptr<const AppCatalog> AppCatalog::build(QList<AppData> apps)
{
    auto catalog = std::make_shared<AppCatalog>();

    // Sorted for people: by the collation of the session's language, case and accents aside
    QCollator collator{QLocale()};
    collator.setCaseSensitivity(Qt::CaseInsensitive);
    collator.setNumericMode(true);
    QList<std::pair<QCollatorSortKey, int>> order;
    order.reserve(apps.size());
    for (int i = 0; i < apps.size(); ++i)
        order.append({collator.sortKey(apps.at(i).name), i});
    std::stable_sort(order.begin(), order.end(), [&apps](const auto &a, const auto &b) {
        const int byName = a.first.compare(b.first);
        return byName != 0 ? byName < 0 : apps.at(a.second).id < apps.at(b.second).id;
    });

    catalog->m_apps.reserve(apps.size());
    catalog->m_keys.reserve(apps.size());
    catalog->m_index.reserve(apps.size());
    for (const auto &[key, i] : order) {
        AppData &app = apps[i];
        Keys keys;
        keys.name = fold(app.name);
        keys.nameWords = words(app.name);
        keys.genericName = fold(app.genericName);
        keys.genericWords = words(app.genericName);
        keys.program = fold(programOf(app.id));
        keys.id = fold(app.id);
        for (const QString &keyword : std::as_const(app.keywords))
            keys.keywords.append(fold(keyword));
        keys.commentWords = words(app.comment);
        catalog->m_index.insert(app.id, int(catalog->m_apps.size()));
        catalog->m_apps.append(std::move(app));
        catalog->m_keys.append(std::move(keys));
    }
    return catalog;
}

const AppData *AppCatalog::find(const QString &id) const
{
    const int index = indexOf(id);
    return index < 0 ? nullptr : &m_apps.at(index);
}

int AppCatalog::rankWord(const Keys &keys, const QString &word) const
{
    if (keys.name == word)
        return WholeName;
    if (keys.name.startsWith(word))
        return NameStart;
    if (anyStartsWith(keys.nameWords, word))
        return NameWordStart;
    if (keys.genericName.startsWith(word) || anyStartsWith(keys.genericWords, word))
        return GenericStart;
    if (keys.program.startsWith(word))
        return ProgramStart;
    if (anyStartsWith(keys.keywords, word))
        return KeywordStart;
    if (keys.name.contains(word))
        return InName;
    if (keys.genericName.contains(word))
        return InGeneric;
    if (keys.id.contains(word))
        return InId;
    if (anyContains(keys.keywords, word))
        return InKeyword;
    if (anyStartsWith(keys.commentWords, word))
        return CommentWordStart;
    return -1;
}

int AppCatalog::rank(int index, const Query &query) const
{
    const Keys &keys = m_keys.at(index);
    int total = 0;
    for (const QString &word : query.words) {
        const int place = rankWord(keys, word);
        if (place < 0)
            return -1;
        total += place;
    }
    return total;
}

} // namespace MaiaApps
