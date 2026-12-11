#include "ExplorerSettings.h"

#include <QDebug>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QSaveFile>

#include "MaiaPaths.hpp"

namespace
{
const auto viewKey = QStringLiteral("view");
// A change is written after this much quiet (a few quick switches: one write)
constexpr int saveDelayMs = 300;

void write(const QString &file, const QByteArray &contents)
{
    QDir().mkpath(QFileInfo(file).absolutePath());
    QSaveFile out(file);
    if (!out.open(QIODevice::WriteOnly) || out.write(contents) != contents.size() || !out.commit())
        qWarning() << "[Maia Files] the settings were not saved:" << file << out.errorString();
}
} // namespace

ExplorerSettings::ExplorerSettings(const QString &file, QObject *parent)
    : QObject(parent)
    , m_file(file)
{
    m_writer.setMaxThreadCount(1);
    m_saveTimer.setSingleShot(true);
    m_saveTimer.setInterval(saveDelayMs);
    connect(&m_saveTimer, &QTimer::timeout, this, &ExplorerSettings::save);
    read();
}

ExplorerSettings::~ExplorerSettings()
{
    flush();
}

ExplorerSettings *ExplorerSettings::create(QQmlEngine *, QJSEngine *)
{
    return new ExplorerSettings(MaiaPaths::configFile(QStringLiteral("maia-files-app.json")));
}

bool ExplorerSettings::isView(const QString &view)
{
    return view == QLatin1String("details") || view == QLatin1String("large") || view == QLatin1String("medium");
}

void ExplorerSettings::setView(const QString &view)
{
    if (!isView(view) || view == m_view)
        return;
    m_view = view;
    m_data.insert(viewKey, view);
    Q_EMIT viewChanged();
    m_saveTimer.start();
}

void ExplorerSettings::flush()
{
    if (m_saveTimer.isActive()) {
        m_saveTimer.stop();
        save();
    }
    m_writer.waitForDone();
}

void ExplorerSettings::read()
{
    QFile in(m_file);
    if (!in.exists())
        return;
    if (!in.open(QIODevice::ReadOnly)) {
        qWarning() << "[Maia Files] the settings could not be read:" << m_file << in.errorString();
        return;
    }
    QJsonParseError error;
    const QJsonDocument document = QJsonDocument::fromJson(in.readAll(), &error);
    if (!document.isObject()) {
        qWarning() << "[Maia Files] the settings are not a JSON object, the defaults are used:" << m_file << error.errorString();
        return;
    }
    m_data = document.object();
    const QString view = m_data.value(viewKey).toString();
    if (isView(view))
        m_view = view;
}

void ExplorerSettings::save()
{
    // The contents now, the disk in the writer's thread
    m_writer.start([file = m_file, contents = QJsonDocument(m_data).toJson(QJsonDocument::Indented)] {
        write(file, contents);
    });
}
