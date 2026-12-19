#include "Audio.h"

namespace MaiaAudio {

Audio::Audio(QObject *parent)
    : QObject(parent)
    , m_outputs(new DevicesModel(DevicesModel::Direction::Outputs, this))
    , m_inputs(new DevicesModel(DevicesModel::Direction::Inputs, this))
    , m_streams(new StreamsModel(this))
{
    auto *connection = AudioConnection::instance();
    connect(connection, &AudioConnection::connectedChanged, this, &Audio::connectedChanged);
    connect(connection, &AudioConnection::stateChanged, this, [this] {
        ++m_revision;
        Q_EMIT stateChanged();
    });
    connect(connection, &AudioConnection::requestFailed, this, &Audio::requestFailed);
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

QString Audio::outputCard() const
{
    const DeviceInfo *d = device(state().outputs);
    return d ? d->card : QString();
}

QStringList Audio::outputProfiles() const
{
    const DeviceInfo *d = device(state().outputs);
    return d ? d->profiles : QStringList();
}

QString Audio::inputCard() const
{
    const DeviceInfo *d = device(state().inputs);
    return d ? d->card : QString();
}

QStringList Audio::inputProfiles() const
{
    const DeviceInfo *d = device(state().inputs);
    return d ? d->profiles : QStringList();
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

QVariantList Audio::profiles(const QString &card, const QStringList &only) const
{
    QVariantList list;
    for (const CardInfo &c : state().cards) {
        if (c.name != card)
            continue;
        for (const ProfileInfo &p : c.profiles)
            if (only.isEmpty() || only.contains(p.name))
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
