#include "FileJob.h"

#include "FilesConnection.h"

namespace MaiaFiles {

FileJob::FileJob(Kind kind, const QStringList &sources, const QString &destination, QObject *parent)
    : QObject(parent)
    , m_kind(kind)
    , m_sources(sources)
    , m_destination(destination)
{
}

FileJob::~FileJob()
{
    // A job that is still running when its object goes (the program ends) is cancelled
    if (m_running && m_id)
        FilesConnection::instance()->cancelJob(m_id);
}

void FileJob::start(int policy)
{
    using K = FilesConnection::JobKind;
    static const K kinds[] = {K::Copy, K::Move, K::Trash, K::Restore, K::Purge, K::EmptyTrash};
    m_id = FilesConnection::instance()->startJob(kinds[m_kind], m_sources, m_destination, policy, this,
                                                 [this](const JobEvent &event) { handle(event); });
}

double FileJob::progress() const
{
    if (!m_hasProgress)
        return m_running ? -1 : 1;
    if (m_totalBytes > 0)
        return qBound(0.0, double(m_doneBytes) / double(m_totalBytes), 1.0);
    if (m_totalItems > 0)
        return qBound(0.0, double(m_doneItems) / double(m_totalItems), 1.0);
    return -1;
}

void FileJob::cancel()
{
    if (!m_running || m_cancelRequested)
        return;
    m_cancelRequested = true;
    FilesConnection::instance()->cancelJob(m_id);
    if (m_question) {
        m_question = 0;
        Q_EMIT conflictChanged();
    }
}

void FileJob::resolve(ConflictChoice choice, bool forAll)
{
    if (!m_question)
        return;
    if (choice == Cancel)
        m_cancelRequested = true;
    FilesConnection::instance()->answerConflict(m_id, m_question, int(choice), forAll);
    m_question = 0;
    m_conflictSource.clear();
    m_conflictExisting.clear();
    Q_EMIT conflictChanged();
}

void FileJob::handle(const JobEvent &event)
{
    switch (event.type) {
    case JobEvent::Progress:
        m_doneBytes = event.doneBytes;
        m_totalBytes = event.totalBytes;
        m_doneItems = event.doneItems;
        m_totalItems = event.totalItems;
        m_current = event.current;
        m_hasProgress = true;
        Q_EMIT progressChanged();
        break;
    case JobEvent::Conflict:
        if (m_cancelRequested) {
            FilesConnection::instance()->answerConflict(m_id, event.question, int(Cancel), true);
            break;
        }
        m_question = event.question;
        m_conflictSource = event.source.toMap();
        m_conflictExisting = event.existing.toMap();
        Q_EMIT conflictChanged();
        break;
    case JobEvent::Finished:
        m_running = false;
        m_ok = event.ok;
        m_cancelled = !event.ok && m_cancelRequested;
        m_message = event.message;
        m_created = event.created;
        if (m_question) {
            m_question = 0;
            Q_EMIT conflictChanged();
        }
        if (event.ok) {
            m_doneBytes = m_totalBytes;
            m_doneItems = m_totalItems;
        }
        Q_EMIT progressChanged();
        Q_EMIT stateChanged();
        Q_EMIT finished();
        break;
    }
}

} // namespace MaiaFiles
