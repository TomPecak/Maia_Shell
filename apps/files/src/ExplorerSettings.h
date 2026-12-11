#pragma once

// ExplorerSettings: what the File Explorer remembers between its runs (singleton of the program's
// own QML module, Maia.FilesApp). For now the view a new tab starts with: the last one the user
// chose (Large icons, Medium icons or Details).
//
// The program's own state, not the files service's: kept in the file of this process,
// ~/.config/maia/<version>/maia-files-app.json (MaiaPaths), a JSON object; keys it does not know
// are kept as they are. Read once at the start (a few bytes, before the first window); a change is
// written a moment later, the latest one only, off the GUI thread (QSaveFile: never half a file).

#include <QJsonObject>
#include <QObject>
#include <QString>
#include <QThreadPool>
#include <QTimer>
#include <QtQml/qqmlregistration.h>

class QQmlEngine;
class QJSEngine;

class ExplorerSettings : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    // The view of a new tab: "details", "large" or "medium"
    Q_PROPERTY(QString view READ view WRITE setView NOTIFY viewChanged)

public:
    // Reads `file` (missing or broken: the defaults)
    explicit ExplorerSettings(const QString &file, QObject *parent = nullptr);
    // Writes a change still waiting
    ~ExplorerSettings() override;
    static ExplorerSettings *create(QQmlEngine *engine, QJSEngine *);

    static QString defaultView() { return QStringLiteral("details"); }
    static bool isView(const QString &view);

    QString file() const { return m_file; }
    QString view() const { return m_view; }
    // An unknown view is ignored
    void setView(const QString &view);

    // Writes a change still waiting now and waits for the writes (the end of the program, tests)
    Q_INVOKABLE void flush();

Q_SIGNALS:
    void viewChanged();

private:
    void read();
    void save();

    QString m_file;
    QJsonObject m_data;
    QString m_view = defaultView();
    // Changes close together are written once
    QTimer m_saveTimer;
    // One writer: the writes reach the file in the order of the changes
    QThreadPool m_writer;
};
