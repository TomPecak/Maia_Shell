#pragma once

// Audio: the sound of the session (QML singleton of Maia.Audio): the outputs, the inputs, the
// applications that play, and the default output and input at hand for a volume control (a
// shell's quick settings, a desktop widget):
//
//   Slider { value: Audio.outputVolume; to: Audio.maxVolume; onMoved: Audio.setOutputVolume(value) }
//   ListView { model: Audio.outputs; delegate: … model.name, model.kind, model.isDefault … }
//
// Data only: icons and wording are the client's (kind tells what a device is). Volumes: 1.0 is
// 100 %; a dragged volume shows the value asked for at once.

#include <QObject>
#include <QVariantList>
#include <QtQml/qqmlregistration.h>

#include "DevicesModel.h"
#include "StreamsModel.h"

class QQmlEngine;
class QJSEngine;

namespace MaiaAudio {

class Audio : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    // The service answers; it has the sound server
    Q_PROPERTY(bool connected READ connected NOTIFY connectedChanged)
    Q_PROPERTY(bool available READ available NOTIFY stateChanged)
    // "PulseAudio (on PipeWire 1.6.2)"
    Q_PROPERTY(QString server READ server NOTIFY stateChanged)
    // 1.0, or 1.5 with overAmplification
    Q_PROPERTY(double maxVolume READ maxVolume NOTIFY stateChanged)
    Q_PROPERTY(bool overAmplification READ overAmplification WRITE setOverAmplification NOTIFY stateChanged)

    Q_PROPERTY(MaiaAudio::DevicesModel *outputs READ outputs CONSTANT)
    Q_PROPERTY(MaiaAudio::DevicesModel *inputs READ inputs CONSTANT)
    Q_PROPERTY(MaiaAudio::StreamsModel *streams READ streams CONSTANT)

    // The default output ("" none) and its state
    Q_PROPERTY(QString defaultOutput READ defaultOutput NOTIFY stateChanged)
    Q_PROPERTY(QString outputName READ outputName NOTIFY stateChanged)
    Q_PROPERTY(int outputKind READ outputKind NOTIFY stateChanged)
    Q_PROPERTY(double outputVolume READ outputVolume NOTIFY stateChanged)
    Q_PROPERTY(bool outputMuted READ outputMuted NOTIFY stateChanged)
    // Its card and the usable profiles its port is in (more than one: a "Configuration" to offer)
    Q_PROPERTY(QString outputCard READ outputCard NOTIFY stateChanged)
    Q_PROPERTY(QStringList outputProfiles READ outputProfiles NOTIFY stateChanged)
    // The default input
    Q_PROPERTY(QString defaultInput READ defaultInput NOTIFY stateChanged)
    Q_PROPERTY(QString inputName READ inputName NOTIFY stateChanged)
    Q_PROPERTY(double inputVolume READ inputVolume NOTIFY stateChanged)
    Q_PROPERTY(bool inputMuted READ inputMuted NOTIFY stateChanged)
    Q_PROPERTY(QString inputCard READ inputCard NOTIFY stateChanged)
    Q_PROPERTY(QStringList inputProfiles READ inputProfiles NOTIFY stateChanged)
    // Grows with every change: bindings that call profiles() or activeProfile() use it as their
    // dependency
    Q_PROPERTY(int revision READ revision NOTIFY stateChanged)

public:
    // What a device is (the contract's DeviceKind)
    enum DeviceKind { Speakers, Headphones, Headset, Hdmi, Usb, Bluetooth, Microphone, LineIn, Other };
    Q_ENUM(DeviceKind)

    explicit Audio(QObject *parent = nullptr);
    static Audio *create(QQmlEngine *, QJSEngine *);

    bool connected() const;
    bool available() const;
    QString server() const;
    double maxVolume() const;
    bool overAmplification() const;
    void setOverAmplification(bool enabled);
    DevicesModel *outputs() const { return m_outputs; }
    DevicesModel *inputs() const { return m_inputs; }
    StreamsModel *streams() const { return m_streams; }

    QString defaultOutput() const;
    QString outputName() const;
    int outputKind() const;
    double outputVolume() const;
    bool outputMuted() const;
    QString outputCard() const;
    QStringList outputProfiles() const;
    QString defaultInput() const;
    QString inputName() const;
    double inputVolume() const;
    bool inputMuted() const;
    QString inputCard() const;
    QStringList inputProfiles() const;
    int revision() const { return m_revision; }

    // Any device by its id; a port of another profile (DevicesModel's active false) switches its
    // card first
    Q_INVOKABLE void setDefault(const QString &id);
    Q_INVOKABLE void setVolume(const QString &id, double volume);
    Q_INVOKABLE void setMuted(const QString &id, bool muted);
    // The default ones
    Q_INVOKABLE void setOutputVolume(double volume);
    Q_INVOKABLE void setOutputMuted(bool muted);
    Q_INVOKABLE void setInputVolume(double volume);
    Q_INVOKABLE void setInputMuted(bool muted);
    // The default output a step (5 %) up or down (volume keys; raised: unmuted)
    Q_INVOKABLE void stepVolume(int steps);

    Q_INVOKABLE void setStreamVolume(quint32 id, double volume);
    Q_INVOKABLE void setStreamMuted(quint32 id, bool muted);
    Q_INVOKABLE void moveStream(quint32 id, const QString &device);

    // A card's profiles ([{ name, description, available }]; `only`: those named) and the active one
    Q_INVOKABLE QVariantList profiles(const QString &card, const QStringList &only = {}) const;
    Q_INVOKABLE QString activeProfile(const QString &card) const;
    Q_INVOKABLE void setProfile(const QString &card, const QString &profile);

Q_SIGNALS:
    void connectedChanged();
    void stateChanged();
    // A request failed: its words, for logs
    void requestFailed(const QString &message);

private:
    const DeviceInfo *device(const QList<DeviceInfo> &devices) const;
    AudioConnection::Done report();

    DevicesModel *m_outputs;
    DevicesModel *m_inputs;
    StreamsModel *m_streams;
    int m_revision = 0;
};

} // namespace MaiaAudio
