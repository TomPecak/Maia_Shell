#pragma once

// FileJob: one job of the files service (copy, move, into the trash, restore, delete for good,
// empty the trash), as Files starts it. Its progress, its questions (a name that exists already
// where an item goes), its end. Data only: how a job is shown (a progress card, a dialog for the
// question) is the program's.
//
//   job.conflictPending  → show job.conflictSource / job.conflictExisting, then
//   job.resolve(FileJob.KeepBoth, applyToAll)
//
// Owned by Files; stays in Files.jobs while it runs and is deleted a while after its end, so a
// binding to a finished job has time to show the result.

#include "FileData.h"

#include <QObject>
#include <QStringList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

namespace MaiaFiles {

class FileJob : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("Files starts jobs")

    Q_PROPERTY(Kind kind READ kind CONSTANT)
    Q_PROPERTY(QStringList sources READ sources CONSTANT)
    Q_PROPERTY(QString destination READ destination CONSTANT)
    Q_PROPERTY(bool running READ running NOTIFY stateChanged)
    Q_PROPERTY(bool ok READ ok NOTIFY stateChanged)
    Q_PROPERTY(bool cancelled READ cancelled NOTIFY stateChanged)
    Q_PROPERTY(QString message READ message NOTIFY stateChanged)
    // The paths the job made (new copies, restored items): to select them
    Q_PROPERTY(QStringList created READ created NOTIFY stateChanged)
    Q_PROPERTY(double doneBytes READ doneBytes NOTIFY progressChanged)
    Q_PROPERTY(double totalBytes READ totalBytes NOTIFY progressChanged)
    Q_PROPERTY(int doneItems READ doneItems NOTIFY progressChanged)
    Q_PROPERTY(int totalItems READ totalItems NOTIFY progressChanged)
    Q_PROPERTY(QString current READ current NOTIFY progressChanged)
    // 0…1, by bytes when known, else by items; -1 before the first progress
    Q_PROPERTY(double progress READ progress NOTIFY progressChanged)
    Q_PROPERTY(bool conflictPending READ conflictPending NOTIFY conflictChanged)
    // Entries as maps (name, size, modified, isDir, iconName…)
    Q_PROPERTY(QVariantMap conflictSource READ conflictSource NOTIFY conflictChanged)
    Q_PROPERTY(QVariantMap conflictExisting READ conflictExisting NOTIFY conflictChanged)

public:
    enum Kind { Copy, Move, Trash, Restore, Purge, EmptyTrash };
    Q_ENUM(Kind)
    // The same values as the contract's ConflictChoice
    enum ConflictChoice { Replace, Skip, KeepBoth, Cancel };
    Q_ENUM(ConflictChoice)

    FileJob(Kind kind, const QStringList &sources, const QString &destination, QObject *parent = nullptr);
    ~FileJob() override;

    Kind kind() const { return m_kind; }
    QStringList sources() const { return m_sources; }
    QString destination() const { return m_destination; }
    bool running() const { return m_running; }
    bool ok() const { return m_ok; }
    bool cancelled() const { return m_cancelled; }
    QString message() const { return m_message; }
    QStringList created() const { return m_created; }
    double doneBytes() const { return double(m_doneBytes); }
    double totalBytes() const { return double(m_totalBytes); }
    int doneItems() const { return int(m_doneItems); }
    int totalItems() const { return int(m_totalItems); }
    QString current() const { return m_current; }
    double progress() const;
    bool conflictPending() const { return m_question != 0; }
    QVariantMap conflictSource() const { return m_conflictSource; }
    QVariantMap conflictExisting() const { return m_conflictExisting; }

    Q_INVOKABLE void cancel();
    // The answer to the pending question; forAll: the same for the job's other conflicts
    Q_INVOKABLE void resolve(MaiaFiles::FileJob::ConflictChoice choice, bool forAll = false);

    // Files: starts it with the connection
    void start(int policy);

Q_SIGNALS:
    void stateChanged();
    void progressChanged();
    void conflictChanged();
    void finished();

private:
    void handle(const JobEvent &event);

    const Kind m_kind;
    const QStringList m_sources;
    const QString m_destination;
    quint64 m_id = 0;
    bool m_running = true;
    bool m_ok = false;
    bool m_cancelled = false;
    bool m_cancelRequested = false;
    QString m_message;
    QStringList m_created;
    quint64 m_doneBytes = 0;
    quint64 m_totalBytes = 0;
    quint32 m_doneItems = 0;
    quint32 m_totalItems = 0;
    bool m_hasProgress = false;
    QString m_current;
    quint64 m_question = 0;
    QVariantMap m_conflictSource;
    QVariantMap m_conflictExisting;
};

} // namespace MaiaFiles
