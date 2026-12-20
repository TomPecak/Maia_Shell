// Maia.Audio against the real audio service, which talks through libpulse to a fake PulseAudio
// server (maia-fake-pulse-server: the laptop's speakers at 70 %, a monitor's HDMI sound, a
// microphone, Firefox playing; no sound at all). What a shell
// or a widget sees (the default output, its volume), what the models hold (no unavailable device
// unless asked, rows changed in place), and the requests: volume (a drag: the latest value shown
// at once and the last one kept), mute, the default device, an application's volume and move, a
// profile, over-amplification.

#include "Audio.h"

#include <QFileInfo>
#include <QProcess>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace MaiaAudio;

namespace {
const QString Speaker = QStringLiteral("alsa_output.pci-0000_00_1f.3.HiFi__Speaker__sink");
const QString Hdmi = QStringLiteral("alsa_output.pci-0000_00_1f.3.HiFi__HDMI1__sink");
const QString Mic = QStringLiteral("alsa_input.pci-0000_00_1f.3.HiFi__Mic1__source");
const QString Card = QStringLiteral("alsa_card.pci-0000_00_1f.3");

int rowOf(const QAbstractItemModel *model, int role, const QVariant &value)
{
    for (int row = 0; row < model->rowCount(); ++row) {
        if (model->data(model->index(row, 0), role) == value)
            return row;
    }
    return -1;
}

QVariant value(const QAbstractItemModel *model, int role, const QVariant &key, int keyRole, int row = -1)
{
    row = row >= 0 ? row : rowOf(model, keyRole, key);
    return model->data(model->index(row, 0), role);
}

bool near(double a, double b)
{
    return std::abs(a - b) < 0.002;
}
} // namespace

class TestAudio : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase();
    void whatAShellSees();
    void theModels();
    void aVolumeDragged();
    void requests();
    void overAmplification();
    void cleanupTestCase();

private:
    // /tmp, short: AF_UNIX paths are limited to about 108 bytes
    QTemporaryDir m_dir{QStringLiteral("/tmp/maq-XXXXXX")};
    QProcess m_pulse;
    QProcess m_service;
    Audio *m_audio = nullptr;
};

void TestAudio::initTestCase()
{
    QVERIFY(m_dir.isValid());
    const QString socket = m_dir.path() + QStringLiteral("/a.sock");
    // Before the first object of the module: the connection reads it once
    qputenv("MAIA_AUDIO_SOCKET", socket.toUtf8());
    const QString pulse = m_dir.path() + QStringLiteral("/pulse.sock");
    m_pulse.setProcessChannelMode(QProcess::ForwardedErrorChannel);
    m_pulse.start(QStringLiteral(MAIA_FAKE_PULSE_SERVER), {pulse});
    QVERIFY(m_pulse.waitForStarted());
    QTRY_VERIFY(QFileInfo::exists(pulse));

    // Nothing of the session that runs the test: its own home (libpulse's cookie), runtime dir and
    // sound server
    QProcessEnvironment env;
    env.insert(QStringLiteral("PATH"), QStringLiteral("/usr/bin:/bin"));
    env.insert(QStringLiteral("HOME"), m_dir.path());
    env.insert(QStringLiteral("XDG_RUNTIME_DIR"), m_dir.path());
    env.insert(QStringLiteral("PULSE_SERVER"), QStringLiteral("unix:") + pulse);
    env.insert(QStringLiteral("MAIA_AUDIO_SOCKET"), socket);
    env.insert(QStringLiteral("MAIA_AUDIO_SETTINGS"), m_dir.path() + QStringLiteral("/maia-audio-service.json"));
    m_service.setProcessEnvironment(env);
    m_service.setProcessChannelMode(QProcess::ForwardedErrorChannel);
    m_service.start(QStringLiteral(MAIA_AUDIO_SERVICE), {});
    QVERIFY(m_service.waitForStarted());
    m_audio = new Audio(this);
    QTRY_VERIFY_WITH_TIMEOUT(m_audio->connected() && m_audio->available(), 10000);
}

void TestAudio::whatAShellSees()
{
    QVERIFY(m_audio->server().contains(QStringLiteral("fake")));
    QCOMPARE(m_audio->defaultOutput(), Speaker);
    QCOMPARE(m_audio->outputName(), QStringLiteral("Speaker"));
    QCOMPARE(m_audio->outputKind(), int(Audio::Speakers));
    QVERIFY(near(m_audio->outputVolume(), 0.7));
    QVERIFY(!m_audio->outputMuted());
    QCOMPARE(m_audio->defaultInput(), Mic);
    QCOMPARE(m_audio->maxVolume(), 1.0);
}

void TestAudio::theModels()
{
    DevicesModel *outputs = m_audio->outputs();
    QCOMPARE(outputs->rowCount(), 2);
    QCOMPARE(value(outputs, DevicesModel::KindRole, Hdmi, DevicesModel::IdRole).toInt(), int(Audio::Hdmi));
    QCOMPARE(outputs->idAt(outputs->defaultRow()), Speaker);
    QCOMPARE(m_audio->inputs()->rowCount(), 1);
    StreamsModel *streams = m_audio->streams();
    QCOMPARE(streams->rowCount(), 1);
    QCOMPARE(streams->data(streams->index(0), StreamsModel::AppNameRole).toString(), QStringLiteral("Firefox"));
    QCOMPARE(streams->data(streams->index(0), StreamsModel::DeviceRole).toString(), Speaker);

    // A change of a row: told in place, no reset, no row taken away and put back
    QSignalSpy changed(outputs, &QAbstractItemModel::dataChanged);
    QSignalSpy reset(outputs, &QAbstractItemModel::modelReset);
    QSignalSpy removed(outputs, &QAbstractItemModel::rowsRemoved);
    m_audio->setMuted(Speaker, true);
    QTRY_VERIFY(m_audio->outputMuted());
    QVERIFY(changed.count() >= 1);
    QCOMPARE(reset.count(), 0);
    QCOMPARE(removed.count(), 0);
    m_audio->setOutputMuted(false);
    QTRY_VERIFY(!m_audio->outputMuted());
}

void TestAudio::aVolumeDragged()
{
    // Only the volume's signal: bindings to the device's name, to the input or to the profiles do
    // not run again while a slider is dragged
    QSignalSpy volumeChanged(m_audio, &Audio::outputVolumeChanged);
    QSignalSpy outputChanged(m_audio, &Audio::outputChanged);
    QSignalSpy inputChanged(m_audio, &Audio::inputChanged);
    QSignalSpy availableChanged(m_audio, &Audio::availableChanged);
    QSignalSpy amplificationChanged(m_audio, &Audio::amplificationChanged);
    QSignalSpy profilesChanged(m_audio->outputProfiles(), &QAbstractItemModel::dataChanged);
    QSignalSpy profilesCurrent(m_audio->outputProfiles(), &ProfilesModel::currentChanged);
    QSignalSpy profilesCount(m_audio->inputProfiles(), &ProfilesModel::countChanged);

    // A slider dragged: many values at once; each shown at once, the last one kept
    for (int step = 1; step <= 20; ++step) {
        m_audio->setOutputVolume(0.7 - step * 0.02);
        QVERIFY(near(m_audio->outputVolume(), 0.7 - step * 0.02));
    }
    QTest::qWait(500);
    QVERIFY(near(m_audio->outputVolume(), 0.3));
    QVERIFY(near(value(m_audio->outputs(), DevicesModel::VolumeRole, Speaker, DevicesModel::IdRole).toDouble(), 0.3));
    QVERIFY(volumeChanged.count() >= 20);
    QCOMPARE(outputChanged.count(), 0);
    QCOMPARE(inputChanged.count(), 0);
    QCOMPARE(availableChanged.count(), 0);
    QCOMPARE(amplificationChanged.count(), 0);
    QCOMPARE(profilesChanged.count(), 0);
    QCOMPARE(profilesCurrent.count(), 0);
    QCOMPARE(profilesCount.count(), 0);
    // Never over the loudest allowed
    m_audio->setOutputVolume(1.4);
    QTRY_VERIFY(near(m_audio->outputVolume(), 1.0));
}

void TestAudio::requests()
{
    // The monitor as the default output, and back
    m_audio->setDefault(Hdmi);
    QTRY_COMPARE(m_audio->defaultOutput(), Hdmi);
    QCOMPARE(m_audio->outputKind(), int(Audio::Hdmi));
    m_audio->setDefault(Speaker);
    QTRY_COMPARE(m_audio->defaultOutput(), Speaker);

    // Firefox quieter, muted, then on the monitor
    StreamsModel *streams = m_audio->streams();
    const quint32 firefox = streams->data(streams->index(0), StreamsModel::IdRole).toUInt();
    m_audio->setStreamVolume(firefox, 0.4);
    QVERIFY(near(streams->data(streams->index(0), StreamsModel::VolumeRole).toDouble(), 0.4));
    m_audio->setStreamMuted(firefox, true);
    m_audio->moveStream(firefox, Hdmi);
    QTRY_COMPARE(streams->data(streams->index(0), StreamsModel::DeviceRole).toString(), Hdmi);
    QTRY_VERIFY(streams->data(streams->index(0), StreamsModel::MutedRole).toBool());
    QVERIFY(near(streams->data(streams->index(0), StreamsModel::VolumeRole).toDouble(), 0.4));

    // The card's profiles; the speakers are in one of them (nothing to offer), the microphone in
    // two (a "Configuration"), "off" and "pro-audio" in none
    QCOMPARE(m_audio->profiles(Card).size(), 4);
    ProfilesModel *outputProfiles = m_audio->outputProfiles();
    ProfilesModel *inputProfiles = m_audio->inputProfiles();
    QCOMPARE(outputProfiles->card(), Card);
    QCOMPARE(outputProfiles->rowCount(), 1);
    QCOMPARE(outputProfiles->current(), QStringLiteral("HiFi (HDMI1, Mic1, Speaker)"));
    QCOMPARE(inputProfiles->rowCount(), 2);
    QCOMPARE(inputProfiles->data(inputProfiles->index(1), ProfilesModel::NameRole).toString(), QStringLiteral("HiFi (HDMI1, Headphones, Mic1)"));
    QVERIFY(inputProfiles->data(inputProfiles->index(0), ProfilesModel::ActiveRole).toBool());
    QVERIFY(!inputProfiles->data(inputProfiles->index(1), ProfilesModel::ActiveRole).toBool());
    // The headphones' port is there, not available (nothing in the jack): not among the outputs
    // shown, but with showUnavailable
    QCOMPARE(m_audio->outputs()->rowCount(), 2);
    m_audio->outputs()->setShowUnavailable(true);
    const int headphones = rowOf(m_audio->outputs(), DevicesModel::IdRole, QStringLiteral("port:alsa_card.pci-0000_00_1f.3:[Out] Headphones"));
    QVERIFY(headphones >= 0);
    QVERIFY(!m_audio->outputs()->data(m_audio->outputs()->index(headphones), DevicesModel::ActiveRole).toBool());
    m_audio->outputs()->setShowUnavailable(false);

    // The headphones' profile: the speakers go, the headphones come (the default on them), and
    // the speakers stay there to choose, as a port of the other profile
    // (chosen as the microphone's configuration)
    QCOMPARE(m_audio->activeProfile(Card), QStringLiteral("HiFi (HDMI1, Mic1, Speaker)"));
    QSignalSpy inputCurrent(inputProfiles, &ProfilesModel::currentChanged);
    m_audio->setInputProfile(QStringLiteral("HiFi (HDMI1, Headphones, Mic1)"));
    QTRY_COMPARE(m_audio->activeProfile(Card), QStringLiteral("HiFi (HDMI1, Headphones, Mic1)"));
    QTRY_COMPARE(inputProfiles->current(), QStringLiteral("HiFi (HDMI1, Headphones, Mic1)"));
    QVERIFY(inputCurrent.count() >= 1);
    QTRY_COMPARE(m_audio->outputKind(), int(Audio::Headphones));
    QCOMPARE(outputProfiles->current(), QStringLiteral("HiFi (HDMI1, Headphones, Mic1)"));
    const QString speakerPort = QStringLiteral("port:alsa_card.pci-0000_00_1f.3:[Out] Speaker");
    QTRY_VERIFY(rowOf(m_audio->outputs(), DevicesModel::IdRole, speakerPort) >= 0);
    // Chosen: the card switches back, the speakers are the default again
    m_audio->setDefault(speakerPort);
    QTRY_COMPARE(m_audio->defaultOutput(), Speaker);
    QCOMPARE(m_audio->activeProfile(Card), QStringLiteral("HiFi (HDMI1, Mic1, Speaker)"));

    // The volume keys: a step down from 100 %
    m_audio->setOutputVolume(1.0);
    QTRY_VERIFY(near(m_audio->outputVolume(), 1.0));
    m_audio->stepVolume(-1);
    QTRY_VERIFY(near(m_audio->outputVolume(), 0.95));

    // What does not exist: told, nothing changes
    QSignalSpy failed(m_audio, &Audio::requestFailed);
    m_audio->setDefault(QStringLiteral("nope"));
    QTRY_COMPARE(failed.count(), 1);
    QCOMPARE(m_audio->defaultOutput(), Speaker);
}

void TestAudio::overAmplification()
{
    QVERIFY(!m_audio->overAmplification());
    m_audio->setOverAmplification(true);
    QTRY_VERIFY(m_audio->overAmplification());
    QCOMPARE(m_audio->maxVolume(), 1.5);
    m_audio->setOutputVolume(1.3);
    QTRY_VERIFY(near(m_audio->outputVolume(), 1.3));
    // Off: back to 100 %
    m_audio->setOverAmplification(false);
    QTRY_VERIFY(!m_audio->overAmplification());
    QTRY_VERIFY(near(m_audio->outputVolume(), 1.0));
}

void TestAudio::cleanupTestCase()
{
    for (QProcess *process : {&m_service, &m_pulse}) {
        if (process->state() != QProcess::NotRunning) {
            process->terminate();
            process->waitForFinished(3000);
        }
    }
}

QTEST_MAIN(TestAudio)
#include "tst_audio.moc"
