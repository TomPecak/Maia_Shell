#pragma once

#include <QObject>
#include <QQmlApplicationEngine>

#include "../Backend.hpp"
#include "FrontendModules.hpp"

class QmlGui : public QObject
{
    Q_OBJECT
public:
    explicit QmlGui(QObject *parent = nullptr,
                    QGuiApplication *app = nullptr,
                    int swapIntervalOption = 0);

    void initQmlEngine();

    void deleteQmlEngineRootObjects();
    // false: its root object was not made (the errors are in the log)
    bool load(const QString &filePath);
    QQmlApplicationEngine &qmlEngine() { return engine; }

private:
    QGuiApplication *m_app = nullptr;
    int m_swapIntervalOption = 0;

    // Declared before the engine: destroyed after it, the symlinks stay until the engine is gone
    FrontendModules frontendModules;
    QQmlApplicationEngine engine;
    Backend backend;
};
