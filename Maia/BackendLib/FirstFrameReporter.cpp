#include "FirstFrameReporter.hpp"

#include <ShellReport.h>

#include <QDebug>
#include <QPointer>
#include <QQmlApplicationEngine>
#include <QQuickWindow>

FirstFrameReporter::FirstFrameReporter(QObject *parent)
    : QObject(parent)
    , m_frontend(qEnvironmentVariable("MAIA_FRONTEND"))
{
}

void FirstFrameReporter::watch(QQmlApplicationEngine &engine)
{
    if (m_frontend.isEmpty())
        return;
    for (QObject *root : engine.rootObjects()) {
        auto *window = qobject_cast<QQuickWindow *>(root);
        if (!window || !window->isVisible())
            continue;
        m_waiting.insert(window);
        // Once: the first frame drawn (in the render thread; handled here, in the GUI thread)
        auto connection = std::make_shared<QMetaObject::Connection>();
        *connection = connect(window, &QQuickWindow::frameSwapped, this, [this, window = QPointer<QQuickWindow>(window), connection] {
            disconnect(*connection);
            framed(window);
        }, Qt::QueuedConnection);
    }
}

void FirstFrameReporter::framed(QQuickWindow *window)
{
    m_waiting.remove(window);
    if (!m_waiting.isEmpty() || m_reported)
        return;
    m_reported = true;
    qInfo().noquote() << "[Maia] the frontend" << m_frontend << "is on screen";
    MaiaFrontends::reportShown(m_frontend);
}
