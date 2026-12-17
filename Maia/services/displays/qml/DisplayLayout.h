#pragma once

// DisplayLayout: a layout of the screens being edited (Maia Settings › Displays), a QML type of
// Maia.Displays and a list model of the screens with their pending values.
//
// It starts as the screens are and follows them while nothing is changed. The page moves the
// screens (moveTo: dropped screens snap edge to edge, never overlapping), picks their size, refresh
// rate, scale, rotation, turns them on and off and chooses the primary one; apply() hands the whole
// layout to the service. Then the user has `confirmSeconds` to keep it (keep()); otherwise, or with
// restore(), the layout before comes back, as GNOME and Windows do (a screen left black, a mode the
// monitor cannot show, cannot lock the user out). The arithmetic is here, the look in the page.

#include <QAbstractListModel>
#include <QRect>
#include <QTimer>
#include <QVariantList>
#include <QtQml/qqmlregistration.h>

#include "DisplaysConnection.h"

namespace MaiaDisplays {

// Where a screen dropped at `wanted` goes: edge to edge with one of `others` (the nearest such
// place that overlaps none), its edges aligned with that screen's when they are close. Alone: 0,0.
QPoint snapped(const QRect &wanted, const QList<QRect> &others, int alignDistance);

// The scales offered for a mode: 100 % to 300 % in quarters, as long as the desktop stays at least
// 800 x 600 logical pixels
QList<double> offeredScales(int width, int height);

class DisplayLayout : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(int count READ rowCount NOTIFY countChanged)
    // Something differs from the screens as they are
    Q_PROPERTY(bool dirty READ dirty NOTIFY dirtyChanged)
    // A layout is on its way to the compositor
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
    // Applied, waiting for keep() or restore(); secondsLeft until it reverts by itself
    Q_PROPERTY(bool confirming READ confirming NOTIFY confirmingChanged)
    Q_PROPERTY(int secondsLeft READ secondsLeft NOTIFY secondsLeftChanged)
    Q_PROPERTY(int confirmSeconds READ confirmSeconds CONSTANT)
    // The last refusal, for logs and a short message ("" none)
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)
    // The row of the primary screen
    Q_PROPERTY(int primaryRow READ primaryRow NOTIFY primaryRowChanged)
    // The rectangle around all screens that are on (logical pixels), for drawing the arrangement
    Q_PROPERTY(QRect bounds READ bounds NOTIFY boundsChanged)
    // Grows with every change: bindings that read data() use it as their dependency
    Q_PROPERTY(int revision READ revision NOTIFY revisionChanged)

public:
    enum Role {
        IdRole = Qt::UserRole + 1,
        NameRole,
        DescriptionRole,
        BuiltInRole,
        EnabledRole,
        PrimaryRole,
        XRole,
        YRole,
        // On the desktop, after the scale and the rotation
        LogicalWidthRole,
        LogicalHeightRole,
        // The mode
        WidthRole,
        HeightRole,
        RefreshRole,
        ScaleRole,
        TransformRole,
        // [{ width, height, preferred }], largest first
        SizesRole,
        // The refresh rates of the chosen size (mHz), highest first
        RefreshRatesRole,
        // offeredScales() of the chosen size
        ScalesRole,
        MakeRole,
        ModelRole,
        // The diagonal in inches from its physical size (0 unknown)
        DiagonalRole,
    };
    Q_ENUM(Role)

    explicit DisplayLayout(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    bool dirty() const;
    bool busy() const { return m_busy; }
    bool confirming() const { return m_confirming; }
    int secondsLeft() const { return m_secondsLeft; }
    int confirmSeconds() const { return 20; }
    QString error() const { return m_error; }
    int primaryRow() const;
    QRect bounds() const;
    int revision() const { return m_revision; }

    // The screens as they are now (drops every change)
    Q_INVOKABLE void reset();
    // A screen dropped at a place (logical pixels): it snaps to the others
    Q_INVOKABLE void moveTo(int row, int x, int y);
    // The mode: a size (its preferred, else highest refresh rate), a refresh rate of that size
    Q_INVOKABLE void setSize(int row, int width, int height);
    Q_INVOKABLE void setRefresh(int row, int refresh);
    Q_INVOKABLE void setScale(int row, double scale);
    Q_INVOKABLE void setTransform(int row, int transform);
    Q_INVOKABLE void setEnabled(int row, bool enabled);
    Q_INVOKABLE void setPrimary(int row);

    // Hands the layout to the service; then confirming
    Q_INVOKABLE void apply();
    Q_INVOKABLE void keep();
    // Not revert(): QAbstractItemModel has a slot of that name views may call
    Q_INVOKABLE void restore();

    // The layout as edited (tests)
    LayoutInfo layout() const { return m_layout; }

Q_SIGNALS:
    void countChanged();
    void dirtyChanged();
    void busyChanged();
    void confirmingChanged();
    void secondsLeftChanged();
    void errorChanged();
    void primaryRowChanged();
    void boundsChanged();
    void revisionChanged();

private:
    const OutputInfo *output(int row) const;
    QRect rectOf(int row) const;
    void changed(int row);
    // Screens that are on stay edge to edge from 0,0 after a change of size or scale
    void tidy();
    void setBusy(bool busy);
    void setConfirming(bool confirming);
    void setError(const QString &error);
    void send(const LayoutInfo &layout, bool confirm);
    void stateChanged();

    LayoutInfo m_layout;
    // The service's state the layout was made from, and the layout before an apply (for revert)
    StateInfo m_base;
    LayoutInfo m_before;
    bool m_busy = false;
    bool m_confirming = false;
    int m_secondsLeft = 0;
    QString m_error;
    QTimer m_countdown;
    int m_revision = 0;
    void bump();
};

} // namespace MaiaDisplays
