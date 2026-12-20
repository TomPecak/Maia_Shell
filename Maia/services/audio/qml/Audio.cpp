#include "Audio.h"

#include <algorithm>
#include <utility>

namespace MaiaAudio {

Audio::Audio(QObject *parent)
    : QObject(parent)
    , m_outputs(new DevicesModel(DevicesModel::Direction::Outputs, this))
    , m_inputs(new DevicesModel(DevicesModel::Direction::Inputs, this))
    , m_streams(new StreamsModel(this))
    , m_outputProfiles(new ProfilesModel(DevicesModel::Direction::Outputs, this))
    , m_inputProfiles(new ProfilesModel(DevicesModel::Direction::Inputs, this))
{
    m_seen = seen();
    auto *connection = AudioConnection::instance();
    connect(connection, &AudioConnection::connectedChanged, this, [this] {
        Q_EMIT connectedChanged();
        update();
    });
    connect(connection, &AudioConnection::stateChanged, this, [this] {
        ++m_revision;
        update();
        Q_EMIT stateChanged();
    });
    connect(connection, &AudioConnection::requestFailed, this, &Audio::requestFailed);
}

Audio::Seen Audio::seen() const
{
    return {available(), server(), maxVolume(), overAmplification(),
            defaultOutput(), outputName(), outputOrigin(), outputKind(), outputVolume(), outputMuted(),
            defaultInput(), inputName(), inputOrigin(), inputVolume(), inputMuted()};
}

// Only the groups whose values changed are told
void Audio::update()
{
    const Seen now = seen();
    const Seen was = std::exchange(m_seen, now);
    if (now.available != was.available || now.server != was.server)
        Q_EMIT availableChanged();
    if (now.maxVolume != was.maxVolume || now.overAmplification != was.overAmplification)
        Q_EMIT amplificationChanged();
    if (now.output != was.output || now.outputName != was.outputName || now.outputOrigin != was.outputOrigin || now.outputKind != was.outputKind)
        Q_EMIT outputChanged();
    if (now.outputVolume != was.outputVolume || now.outputMuted != was.outputMuted)
        Q_EMIT outputVolumeChanged();
    if (now.input != was.input || now.inputName != was.inputName || now.inputOrigin != was.inputOrigin)
        Q_EMIT inputChanged();
    if (now.inputVolume != was.inputVolume || now.inputMuted != was.inputMuted)
        Q_EMIT inputVolumeChanged();
}

Audio *Audio::create(QQmlEngine *, QJSEngine *)
{
    return new Audio;
}

static const StateInfo &state()
{
    return AudioConnection::instance()->state();
}

bool Audio::connected() const
{
    return AudioConnection::instance()->isConnected();
}

bool Audio::available() const
{
    return connected() && state().available;
}

QString Audio::server() const
{
    return state().server;
}

double Audio::maxVolume() const
{
    return state().maxVolume;
}

bool Audio::overAmplification() const
{
    return state().overAmplification;
}

AudioConnection::Done Audio::report()
{
    return [this](Error error, const QString &message) {
        if (error != Error::None)
            Q_EMIT requestFailed(message);
    };
}

void Audio::setOverAmplification(bool enabled)
{
    AudioConnection::instance()->setOverAmplification(enabled, report());
}

const DeviceInfo *Audio::device(const QList<DeviceInfo> &devices) const
{
    for (const DeviceInfo &d : devices) {
        if (d.isDefault)
            return &d;
    }
    return nullptr;
}

QString Audio::defaultOutput() const
{
    const DeviceInfo *d = device(state().outputs);
    return d ? d->id : QString();
}

QString Audio::outputName() const
{
    const DeviceInfo *d = device(state().outputs);
    return d ? d->name : QString();
}

int Audio::outputKind() const
{
    const DeviceInfo *d = device(state().outputs);
    return d ? d->kind : Other;
}

double Audio::outputVolume() const
{
    const DeviceInfo *d = device(state().outputs);
    return d ? d->volume : 0;
}

bool Audio::outputMuted() const
{
    const DeviceInfo *d = device(state().outputs);
    return d && d->muted;
}

QString Audio::outputOrigin() const
{
    const DeviceInfo *d = device(state().outputs);
    return d ? d->origin : QString();
}

QString Audio::inputOrigin() const
{
    const DeviceInfo *d = device(state().inputs);
    return d ? d->origin : QString();
}

QString Audio::defaultInput() const
{
    const DeviceInfo *d = device(state().inputs);
    return d ? d->id : QString();
}

QString Audio::inputName() const
{
    const DeviceInfo *d = device(state().inputs);
    return d ? d->name : QString();
}

double Audio::inputVolume() const
{
    const DeviceInfo *d = device(state().inputs);
    return d ? d->volume : 0;
}

bool Audio::inputMuted() const
{
    const DeviceInfo *d = device(state().inputs);
    return d && d->muted;
}

void Audio::setDefault(const QString &id)
{
    AudioConnection::instance()->setDefault(id, report());
}

void Audio::setVolume(const QString &id, double volume)
{
    AudioConnection::instance()->setVolume(id, float(std::clamp(volume, 0.0, maxVolume())));
}

void Audio::setMuted(const QString &id, bool muted)
{
    AudioConnection::instance()->setMuted(id, muted, report());
}

void Audio::setOutputVolume(double volume)
{
    if (const QString id = defaultOutput(); !id.isEmpty())
        setVolume(id, volume);
}

void Audio::setOutputMuted(bool muted)
{
    if (const QString id = defaultOutput(); !id.isEmpty())
        setMuted(id, muted);
}

void Audio::setInputVolume(double volume)
{
    if (const QString id = defaultInput(); !id.isEmpty())
        setVolume(id, volume);
}

void Audio::setInputMuted(bool muted)
{
    if (const QString id = defaultInput(); !id.isEmpty())
        setMuted(id, muted);
}

void Audio::stepVolume(int steps)
{
    AudioConnection::instance()->stepVolume(steps, report());
}

void Audio::setStreamVolume(quint32 id, double volume)
{
    AudioConnection::instance()->setStreamVolume(id, float(std::clamp(volume, 0.0, maxVolume())));
}

void Audio::setStreamMuted(quint32 id, bool muted)
{
    AudioConnection::instance()->setStreamMuted(id, muted, report());
}

void Audio::moveStream(quint32 id, const QString &device)
{
    AudioConnection::instance()->moveStream(id, device, report());
}

void Audio::setOutputProfile(const QString &profile)
{
    if (const QString card = m_outputProfiles->card(); !card.isEmpty())
        setProfile(card, profile);
}

void Audio::setInputProfile(const QString &profile)
{
    if (const QString card = m_inputProfiles->card(); !card.isEmpty())
        setProfile(card, profile);
}

QVariantList Audio::profiles(const QString &card) const
{
    QVariantList list;
    for (const CardInfo &c : state().cards) {
        if (c.name != card)
            continue;
        for (const ProfileInfo &p : c.profiles)
            list.append(QVariantMap{{QStringLiteral("name"), p.name}, {QStringLiteral("description"), p.description}, {QStringLiteral("available"), p.available}});
    }
    return list;
}

QString Audio::activeProfile(const QString &card) const
{
    for (const CardInfo &c : state().cards) {
        if (c.name == card)
            return c.activeProfile;
    }
    return {};
}

void Audio::setProfile(const QString &card, const QString &profile)
{
    AudioConnection::instance()->setProfile(card, profile, report());
}

} // namespace MaiaAudio
