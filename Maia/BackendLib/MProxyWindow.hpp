#pragma once

// MProxyWindow: a window of the shell in a process of its own (appMaiaServer --mode client
// --source <file>), so that its animations have the render loop of their process to themselves
// (one animated window per process, see main.cpp).
//
//   MProxyWindow { source: "LayerTop.qml"; proxyVisible: true }
//
// Not an item of the scene: on Wayland a program cannot place its windows, the window file places
// itself (layer-shell anchors, its own width and height). The process starts as soon as the
// object is complete (and again when the source is set later), ends when the object goes.
// proxyVisible shows and hides the window through the process's local socket, and follows what
// the window says of itself.

#include <QObject>
#include <QProcess>
#include <QQmlParserStatus>
#include <QUrl>
#include <QtQml/qqmlregistration.h>

#include "./client/private/ProxyWindowController.hpp"

class MProxyWindow : public QObject, public QQmlParserStatus
{
    Q_OBJECT
    Q_INTERFACES(QQmlParserStatus)
    QML_ELEMENT
    Q_PROPERTY(QUrl source READ source WRITE setSource NOTIFY sourceChanged)
    Q_PROPERTY(int swapInterval READ swapInterval WRITE setSwapInterval NOTIFY swapIntervalChanged)
    Q_PROPERTY(bool proxyVisible READ proxyVisible WRITE setProxyVisible NOTIFY proxyVisibleChanged)

public:
    explicit MProxyWindow(QObject *parent = nullptr);
    ~MProxyWindow() override;

    void classBegin() override {}
    void componentComplete() override;

    //source
    QUrl source() const { return m_sourceUrl; }
    void setSource(const QUrl &source);

    //proxyVisible
    bool proxyVisible() const;
    void setProxyVisible(bool visible);

    //swap interwal
    int swapInterval() const;
    void setSwapInterval(const int swapInterval);

Q_SIGNALS:
    void sourceChanged();
    void swapIntervalChanged();
    void proxyVisibleChanged();

private Q_SLOTS:
    void onProcessStarted();
    void onProcessReadyReadStandardOutput();
    void onProcessReadyReadStandardError();
    void handleVisibleReceived(bool visible);
    void handleProxyWindowConnected();

private:
    void startProcess();
    void stopProcess();

    QProcess *m_process;
    QUrl m_sourceUrl;
    ProxyWindowController *m_winController;
    QString m_serverName;

    int m_swapInterval;
    bool m_proxyWindowVisible = false;
    // Its properties are set: the process may start
    bool m_complete = false;
};
