#pragma once

// ScreensModel: the screens Qt knows, as a list model (a QML type of Maia.Displays), for a window
// per screen (a wallpaper on every screen):
//
//   Instantiator {
//       // the others: the desktop has its own
//       model: ScreensModel { except: desktop.ScreenPlacement.windowScreen }
//       delegate: Window {
//           required property var model
//           ScreenPlacement.screen: model.screen
//       }
//   }
//
// Rows come and go one by one as screens are plugged in and out (or `except` changes), so a view
// makes or drops only that screen's window. Roles: screen (QScreen), name (its connector, "DP-1").

#include <QAbstractListModel>
#include <QPointer>
#include <QScreen>
#include <QtQml/qqmlregistration.h>

namespace MaiaDisplays {

class ScreensModel : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT

    // A screen left out (null: none)
    Q_PROPERTY(QScreen *except READ except WRITE setExcept NOTIFY exceptChanged)
    Q_PROPERTY(int count READ rowCount NOTIFY countChanged)

public:
    enum Role {
        ScreenRole = Qt::UserRole + 1,
        NameRole,
    };
    Q_ENUM(Role)

    explicit ScreensModel(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    QScreen *except() const { return m_except; }
    void setExcept(QScreen *screen);

Q_SIGNALS:
    void exceptChanged();
    void countChanged();

private:
    // The rows to Qt's screens without `except`, a row at a time
    void sync();

    QList<QScreen *> m_screens;
    QPointer<QScreen> m_except;
};

} // namespace MaiaDisplays
