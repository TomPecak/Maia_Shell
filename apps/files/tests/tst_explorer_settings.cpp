// What Maia Files remembers between its runs (ExplorerSettings): the view of a new tab, in the
// file of the process. Each test on a file of its own in a temporary directory.

#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include "ExplorerSettings.h"

class TestExplorerSettings : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_dir;
    int m_count = 0;

    QString newFile() { return m_dir.filePath(QStringLiteral("maia-files-app-%1.json").arg(++m_count)); }

    static QJsonObject contents(const QString &file)
    {
        QFile in(file);
        if (!in.open(QIODevice::ReadOnly))
            return {};
        return QJsonDocument::fromJson(in.readAll()).object();
    }

    static void put(const QString &file, const QByteArray &contents)
    {
        QFile out(file);
        QVERIFY(out.open(QIODevice::WriteOnly));
        out.write(contents);
    }

private Q_SLOTS:
    void initTestCase() { QVERIFY(m_dir.isValid()); }

    void aFirstRun_startsWithDetails_andWritesNothing()
    {
        const QString file = newFile();
        {
            ExplorerSettings settings(file);
            QCOMPARE(settings.view(), QStringLiteral("details"));
        }
        QVERIFY(!QFile::exists(file));
    }

    void theChosenView_isThereAtTheNextRun()
    {
        const QString file = newFile();
        {
            ExplorerSettings settings(file);
            QSignalSpy changed(&settings, &ExplorerSettings::viewChanged);
            settings.setView(QStringLiteral("large"));
            QCOMPARE(settings.view(), QStringLiteral("large"));
            QCOMPARE(changed.count(), 1);
        }
        QCOMPARE(contents(file).value(QStringLiteral("view")).toString(), QStringLiteral("large"));
        ExplorerSettings next(file);
        QCOMPARE(next.view(), QStringLiteral("large"));
    }

    void aChange_isWrittenAMomentLater_withoutTheProgramEnding()
    {
        const QString file = newFile();
        ExplorerSettings settings(file);
        settings.setView(QStringLiteral("medium"));
        // Not at once: quick switches are one write, later
        QVERIFY(!QFile::exists(file));
        QTRY_COMPARE_WITH_TIMEOUT(contents(file).value(QStringLiteral("view")).toString(), QStringLiteral("medium"), 3000);
    }

    void quickSwitches_endWithTheLastOne()
    {
        const QString file = newFile();
        ExplorerSettings settings(file);
        settings.setView(QStringLiteral("large"));
        settings.setView(QStringLiteral("medium"));
        settings.setView(QStringLiteral("details"));
        settings.flush();
        QCOMPARE(contents(file).value(QStringLiteral("view")).toString(), QStringLiteral("details"));
    }

    void anUnknownView_isIgnored()
    {
        const QString file = newFile();
        ExplorerSettings settings(file);
        QSignalSpy changed(&settings, &ExplorerSettings::viewChanged);
        settings.setView(QStringLiteral("tiles"));
        settings.setView(QString());
        QCOMPARE(settings.view(), QStringLiteral("details"));
        QCOMPARE(changed.count(), 0);
        settings.flush();
        QVERIFY(!QFile::exists(file));
    }

    void anUnknownOrBrokenFile_givesTheDefault()
    {
        const QString broken = newFile();
        put(broken, "{ not json");
        QCOMPARE(ExplorerSettings(broken).view(), QStringLiteral("details"));

        const QString unknown = newFile();
        put(unknown, R"({"view": "tiles"})");
        QCOMPARE(ExplorerSettings(unknown).view(), QStringLiteral("details"));
    }

    void otherKeys_areKept()
    {
        const QString file = newFile();
        put(file, R"({"view": "medium", "later": {"a": 1}})");
        {
            ExplorerSettings settings(file);
            QCOMPARE(settings.view(), QStringLiteral("medium"));
            settings.setView(QStringLiteral("large"));
        }
        const QJsonObject saved = contents(file);
        QCOMPARE(saved.value(QStringLiteral("view")).toString(), QStringLiteral("large"));
        QCOMPARE(saved.value(QStringLiteral("later")).toObject().value(QStringLiteral("a")).toInt(), 1);
    }

    void aMissingDirectory_isMade()
    {
        const QString file = m_dir.filePath(QStringLiteral("new/dir/maia-files-app.json"));
        {
            ExplorerSettings settings(file);
            settings.setView(QStringLiteral("large"));
        }
        QCOMPARE(contents(file).value(QStringLiteral("view")).toString(), QStringLiteral("large"));
    }
};

QTEST_GUILESS_MAIN(TestExplorerSettings)
#include "tst_explorer_settings.moc"
