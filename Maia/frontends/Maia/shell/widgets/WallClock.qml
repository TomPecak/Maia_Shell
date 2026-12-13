import QtQuick

// The time for the widgets: ticks at the start of every second while a face shows the seconds,
// else at the start of every minute (no ticking in between).
QtObject {
    id: clock

    property bool seconds: false
    property date now: new Date()

    onSecondsChanged: {
        ticker.interval = 1
        ticker.restart()
    }

    property Timer ticker: Timer {
        running: true
        triggeredOnStart: true
        onTriggered: {
            clock.now = new Date()
            const ms = clock.now.getMilliseconds()
            interval = clock.seconds ? 1000 - ms + 5 : (60 - clock.now.getSeconds()) * 1000 - ms + 50
            restart()
        }
    }
}
