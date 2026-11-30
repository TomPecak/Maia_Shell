#include "IconThemeProvider.hpp"

#include <QElapsedTimer>
#include <QHash>
#include <QIcon>
#include <QImage>
#include <QMutex>
#include <QPixmap>
#include <QQueue>

#include <atomic>

namespace {

// GUI time for icons per turn of the event loop: the rest waits for the next turn, after the frame
constexpr qint64 kBudgetNs = 4'000'000;
// Rendered icons kept (a few hundred: every application of a menu, at one or two sizes)
constexpr qsizetype kCacheSize = 1024;

QString keyOf(const QString &id, const QSize &size)
{
    return id + QLatin1Char('@') + QString::number(size.width()) + QLatin1Char('x') + QString::number(size.height());
}

// The icons rendered, for every thread (QImage copies are safe between threads)
class IconCache
{
public:
    bool find(const QString &key, QImage *image)
    {
        QMutexLocker locker(&m_mutex);
        const auto it = m_images.constFind(key);
        if (it == m_images.cend())
            return false;
        *image = *it;
        return true;
    }

    void insert(const QString &key, const QImage &image)
    {
        QMutexLocker locker(&m_mutex);
        if (m_images.contains(key))
            return;
        // The oldest first out
        if (m_order.size() >= kCacheSize)
            m_images.remove(m_order.dequeue());
        m_images.insert(key, image);
        m_order.enqueue(key);
    }

private:
    QMutex m_mutex;
    QHash<QString, QImage> m_images;
    QQueue<QString> m_order;
};

IconCache &cache()
{
    static IconCache instance;
    return instance;
}

class IconResponse;

// One icon asked for; the response is null once the reader has dropped it
struct Job {
    QString id;
    QSize size;
    QString key;
    std::atomic<bool> cancelled = false;
    QMutex mutex;
    IconResponse *response = nullptr;
};

class IconResponse : public QQuickImageResponse
{
public:
    explicit IconResponse(std::shared_ptr<Job> job)
        : m_job(std::move(job))
    {
        m_job->response = this;
    }

    ~IconResponse() override
    {
        QMutexLocker locker(&m_job->mutex);
        m_job->response = nullptr;
    }

    QQuickTextureFactory *textureFactory() const override
    {
        return QQuickTextureFactory::textureFactoryForImage(m_image);
    }

    void cancel() override
    {
        m_job->cancelled = true;
    }

    // Any thread, with the job's mutex held (the response is still there). The end is announced in
    // the response's own thread, the reader's: by then the reader listens to it.
    void finishWith(const QImage &image)
    {
        m_image = image;
        QMetaObject::invokeMethod(this, [this] { Q_EMIT finished(); }, Qt::QueuedConnection);
    }

private:
    std::shared_ptr<Job> m_job;
    QImage m_image;
};

QImage render(const QString &id, const QSize &size)
{
    // An Icon= of a desktop entry may be a file instead of a name of the theme
    QIcon icon = id.startsWith(QLatin1Char('/')) ? QIcon(id) : QIcon::fromTheme(id);
    if (icon.isNull())
        icon = QIcon::fromTheme(QStringLiteral("application-x-desktop"));
    QImage image = icon.pixmap(size, 1.0).toImage();
    if (image.isNull()) {
        // No icon theme (no graphical session): an empty icon, not an error
        image = QImage(size, QImage::Format_ARGB32_Premultiplied);
        image.fill(Qt::transparent);
    }
    return image;
}

} // namespace

// Renders the icons asked for, in the GUI thread, a few milliseconds per turn of the event loop
class IconRenderer : public QObject
{
public:
    // Any thread
    void add(std::shared_ptr<Job> job)
    {
        QMutexLocker locker(&m_mutex);
        m_jobs.enqueue(std::move(job));
        if (!m_scheduled) {
            m_scheduled = true;
            QMetaObject::invokeMethod(this, &IconRenderer::run, Qt::QueuedConnection);
        }
    }

private:
    // GUI thread
    void run()
    {
        QElapsedTimer timer;
        timer.start();
        while (true) {
            std::shared_ptr<Job> job;
            {
                QMutexLocker locker(&m_mutex);
                if (m_jobs.isEmpty()) {
                    m_scheduled = false;
                    return;
                }
                job = m_jobs.dequeue();
            }
            if (job->cancelled)
                continue;
            QImage image;
            // The same icon may have been asked for twice before it was rendered once
            if (!cache().find(job->key, &image)) {
                image = render(job->id, job->size);
                cache().insert(job->key, image);
            }
            {
                QMutexLocker locker(&job->mutex);
                if (job->response)
                    job->response->finishWith(image);
            }
            if (timer.nsecsElapsed() >= kBudgetNs) {
                // The rest after this turn (a frame may be due)
                QMetaObject::invokeMethod(this, &IconRenderer::run, Qt::QueuedConnection);
                return;
            }
        }
    }

    QMutex m_mutex;
    QQueue<std::shared_ptr<Job>> m_jobs;
    bool m_scheduled = false;
};

IconThemeProvider::IconThemeProvider()
    : m_renderer(std::make_unique<IconRenderer>())
{
}

IconThemeProvider::~IconThemeProvider() = default;

QQuickImageResponse *IconThemeProvider::requestImageResponse(const QString &id, const QSize &requestedSize)
{
    const QSize size = requestedSize.isValid() && !requestedSize.isEmpty() ? requestedSize : QSize(32, 32);
    auto job = std::make_shared<Job>();
    job->id = id;
    job->size = size;
    job->key = keyOf(id, size);
    auto *response = new IconResponse(job);

    QImage image;
    if (cache().find(job->key, &image)) {
        QMutexLocker locker(&job->mutex);
        response->finishWith(image);
    } else {
        m_renderer->add(std::move(job));
    }
    return response;
}
