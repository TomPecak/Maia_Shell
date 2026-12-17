#include "DisplayLayout.h"

#include <QSet>
#include <QVariantMap>

#include <algorithm>
#include <cmath>
#include <limits>

namespace MaiaDisplays {

namespace {

bool sideways(int transform)
{
    // rotate90, rotate270, flipped90, flipped270
    return transform == 1 || transform == 3 || transform == 5 || transform == 7;
}

QSize logicalSize(const OutputConfigInfo &c)
{
    const int w = int(std::lround(c.width / c.scale));
    const int h = int(std::lround(c.height / c.scale));
    return sideways(c.transform) ? QSize(h, w) : QSize(w, h);
}

bool overlapsAny(const QRect &rect, const QList<QRect> &others)
{
    return std::any_of(others.begin(), others.end(), [&](const QRect &o) { return o.intersects(rect); });
}

} // namespace

QPoint snapped(const QRect &wanted, const QList<QRect> &others, int alignDistance)
{
    if (others.isEmpty())
        return {0, 0};
    const int w = wanted.width();
    const int h = wanted.height();
    // Along an edge: slides freely, but stays touching (at least a pixel of overlap) and aligns with
    // the other's edges or middle when it is close to them
    auto along = [alignDistance](int value, int size, int otherStart, int otherSize) {
        const int lowest = otherStart - size + 1;
        const int highest = otherStart + otherSize - 1;
        value = std::clamp(value, lowest, highest);
        for (int aligned : {otherStart, otherStart + otherSize - size, otherStart + (otherSize - size) / 2}) {
            if (std::abs(value - aligned) <= alignDistance)
                return aligned;
        }
        return value;
    };
    QPoint best = wanted.topLeft();
    qint64 bestDistance = std::numeric_limits<qint64>::max();
    for (const QRect &o : others) {
        const QList<QPoint> candidates{
            {o.x() + o.width(), along(wanted.y(), h, o.y(), o.height())}, // right of it
            {o.x() - w, along(wanted.y(), h, o.y(), o.height())},         // left of it
            {along(wanted.x(), w, o.x(), o.width()), o.y() + o.height()}, // below it
            {along(wanted.x(), w, o.x(), o.width()), o.y() - h},          // above it
        };
        for (const QPoint &p : candidates) {
            if (overlapsAny(QRect(p, wanted.size()), others))
                continue;
            const qint64 dx = p.x() - wanted.x();
            const qint64 dy = p.y() - wanted.y();
            if (dx * dx + dy * dy < bestDistance) {
                bestDistance = dx * dx + dy * dy;
                best = p;
            }
        }
    }
    return best;
}

QList<double> offeredScales(int width, int height)
{
    QList<double> scales;
    for (double scale = 1.0; scale <= 3.0 + 1e-9; scale += 0.25) {
        if (width / scale >= 800 - 1e-9 && height / scale >= 600 - 1e-9)
            scales.append(scale);
    }
    if (scales.isEmpty())
        scales.append(1.0);
    return scales;
}

DisplayLayout::DisplayLayout(QObject *parent)
    : QAbstractListModel(parent)
{
    m_countdown.setInterval(1000);
    connect(&m_countdown, &QTimer::timeout, this, [this] {
        m_secondsLeft = std::max(0, m_secondsLeft - 1);
        Q_EMIT secondsLeftChanged();
        if (m_secondsLeft == 0)
            restore();
    });
    connect(DisplaysConnection::instance(), &DisplaysConnection::stateChanged, this, &DisplayLayout::stateChanged);
    reset();
}

const OutputInfo *DisplayLayout::output(int row) const
{
    if (row < 0 || row >= m_layout.outputs.size())
        return nullptr;
    const QString &id = m_layout.outputs.at(row).id;
    auto found = std::find_if(m_base.outputs.begin(), m_base.outputs.end(), [&](const OutputInfo &o) { return o.id == id; });
    return found == m_base.outputs.end() ? nullptr : &*found;
}

QRect DisplayLayout::rectOf(int row) const
{
    const OutputConfigInfo &c = m_layout.outputs.at(row);
    return QRect(QPoint(c.x, c.y), logicalSize(c));
}

int DisplayLayout::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_layout.outputs.size());
}

QVariant DisplayLayout::data(const QModelIndex &index, int role) const
{
    const OutputInfo *o = index.isValid() ? output(index.row()) : nullptr;
    if (!o)
        return {};
    const OutputConfigInfo &c = m_layout.outputs.at(index.row());
    switch (role) {
    case IdRole: return c.id;
    case Qt::DisplayRole:
    case NameRole: return o->name;
    case DescriptionRole: return o->description;
    case MakeRole: return o->make;
    case ModelRole: return o->model;
    case DiagonalRole:
        return o->physicalWidth > 0 && o->physicalHeight > 0
                   ? std::round(std::hypot(double(o->physicalWidth), double(o->physicalHeight)) / 25.4 * 10) / 10
                   : 0.0;
    case BuiltInRole: return o->builtIn;
    case EnabledRole: return c.enabled;
    case PrimaryRole: return c.id == m_layout.primary;
    case XRole: return c.x;
    case YRole: return c.y;
    case LogicalWidthRole: return logicalSize(c).width();
    case LogicalHeightRole: return logicalSize(c).height();
    case WidthRole: return c.width;
    case HeightRole: return c.height;
    case RefreshRole: return c.refresh;
    case ScaleRole: return c.scale;
    case TransformRole: return c.transform;
    case SizesRole: {
        QVariantList sizes;
        QSet<QPair<quint32, quint32>> seen;
        QList<ModeInfo> modes = o->modes;
        std::stable_sort(modes.begin(), modes.end(), [](const ModeInfo &a, const ModeInfo &b) {
            return quint64(a.width) * a.height > quint64(b.width) * b.height;
        });
        for (const ModeInfo &m : modes) {
            if (seen.contains({m.width, m.height}))
                continue;
            seen.insert({m.width, m.height});
            const bool preferred = std::any_of(o->modes.begin(), o->modes.end(), [&](const ModeInfo &p) {
                return p.preferred && p.width == m.width && p.height == m.height;
            });
            sizes.append(QVariantMap{{QStringLiteral("width"), m.width}, {QStringLiteral("height"), m.height},
                                     {QStringLiteral("preferred"), preferred}});
        }
        return sizes;
    }
    case RefreshRatesRole: {
        QList<quint32> rates;
        for (const ModeInfo &m : o->modes) {
            if (m.width == c.width && m.height == c.height && !rates.contains(m.refresh))
                rates.append(m.refresh);
        }
        std::sort(rates.begin(), rates.end(), std::greater<>());
        QVariantList list;
        for (quint32 r : rates)
            list.append(r);
        return list;
    }
    case ScalesRole: {
        QVariantList list;
        for (double s : offeredScales(int(c.width), int(c.height)))
            list.append(s);
        return list;
    }
    }
    return {};
}

QHash<int, QByteArray> DisplayLayout::roleNames() const
{
    return {
        {IdRole, "outputId"},
        {NameRole, "name"},
        {DescriptionRole, "description"},
        {BuiltInRole, "builtIn"},
        {EnabledRole, "enabled"},
        {PrimaryRole, "primary"},
        {XRole, "x"},
        {YRole, "y"},
        {LogicalWidthRole, "logicalWidth"},
        {LogicalHeightRole, "logicalHeight"},
        {WidthRole, "width"},
        {HeightRole, "height"},
        {RefreshRole, "refresh"},
        {ScaleRole, "scale"},
        {TransformRole, "transform"},
        {SizesRole, "sizes"},
        {RefreshRatesRole, "refreshRates"},
        {ScalesRole, "scales"},
        {MakeRole, "make"},
        {ModelRole, "modelName"},
        {DiagonalRole, "diagonal"},
    };
}

bool DisplayLayout::dirty() const
{
    return !(m_layout == currentLayout(m_base));
}

int DisplayLayout::primaryRow() const
{
    for (int i = 0; i < m_layout.outputs.size(); ++i) {
        if (m_layout.outputs.at(i).id == m_layout.primary)
            return i;
    }
    return -1;
}

QRect DisplayLayout::bounds() const
{
    QRect rect;
    for (int i = 0; i < m_layout.outputs.size(); ++i) {
        if (m_layout.outputs.at(i).enabled)
            rect = rect.united(rectOf(i));
    }
    return rect;
}

void DisplayLayout::bump()
{
    ++m_revision;
    Q_EMIT revisionChanged();
}

void DisplayLayout::reset()
{
    const int before = rowCount();
    beginResetModel();
    m_base = DisplaysConnection::instance()->state();
    m_layout = currentLayout(m_base);
    endResetModel();
    if (rowCount() != before)
        Q_EMIT countChanged();
    Q_EMIT dirtyChanged();
    Q_EMIT primaryRowChanged();
    Q_EMIT boundsChanged();
    bump();
}

void DisplayLayout::stateChanged()
{
    const StateInfo &state = DisplaysConnection::instance()->state();
    QStringList now, then;
    for (const OutputInfo &o : state.outputs)
        now.append(o.id);
    for (const OutputInfo &o : m_base.outputs)
        then.append(o.id);
    std::sort(now.begin(), now.end());
    std::sort(then.begin(), then.end());
    // Nothing edited, or other screens now (the edits are for screens that are gone): start over
    if (!dirty() || now != then || m_busy || m_confirming) {
        reset();
    } else {
        // The same screens, edits pending: their modes may have changed, the edits stay
        m_base = state;
        Q_EMIT dirtyChanged();
        bump();
    }
}

void DisplayLayout::changed(int)
{
    // Other screens may move too (tidy): every row
    tidy();
    Q_EMIT dataChanged(index(0), index(rowCount() - 1));
    Q_EMIT dirtyChanged();
    Q_EMIT boundsChanged();
    Q_EMIT primaryRowChanged();
    setError({});
    bump();
}

void DisplayLayout::tidy()
{
    // The screens that are on, from the top left: each one snapped to the ones placed before it
    QList<int> rows;
    for (int i = 0; i < m_layout.outputs.size(); ++i) {
        if (m_layout.outputs.at(i).enabled)
            rows.append(i);
    }
    std::sort(rows.begin(), rows.end(), [this](int a, int b) {
        const QRect ra = rectOf(a), rb = rectOf(b);
        return std::pair(ra.x(), ra.y()) < std::pair(rb.x(), rb.y());
    });
    QList<QRect> placed;
    for (int row : rows) {
        const QRect rect = rectOf(row);
        const bool touching = std::any_of(placed.begin(), placed.end(), [&](const QRect &o) {
            return o.adjusted(-1, -1, 1, 1).intersects(rect) && !o.intersects(rect);
        });
        // The first stays where it is; each next one touches the ones before it
        if (!placed.isEmpty() && (overlapsAny(rect, placed) || !touching)) {
            const QPoint p = snapped(rect, placed, 0);
            m_layout.outputs[row].x = p.x();
            m_layout.outputs[row].y = p.y();
        }
        placed.append(rectOf(row));
    }
    // From 0,0
    const QRect all = bounds();
    for (auto &c : m_layout.outputs) {
        c.x -= all.x();
        c.y -= all.y();
    }
}

void DisplayLayout::moveTo(int row, int x, int y)
{
    if (!output(row) || !m_layout.outputs.at(row).enabled)
        return;
    QList<QRect> others;
    for (int i = 0; i < m_layout.outputs.size(); ++i) {
        if (i != row && m_layout.outputs.at(i).enabled)
            others.append(rectOf(i));
    }
    const QSize size = logicalSize(m_layout.outputs.at(row));
    // Aligning within about 5 % of the screen's size
    const QPoint p = snapped(QRect(QPoint(x, y), size), others, std::max(size.width(), size.height()) / 20);
    m_layout.outputs[row].x = p.x();
    m_layout.outputs[row].y = p.y();
    changed(row);
}

void DisplayLayout::setSize(int row, int width, int height)
{
    const OutputInfo *o = output(row);
    if (!o)
        return;
    const ModeInfo *best = nullptr;
    for (const ModeInfo &m : o->modes) {
        if (int(m.width) != width || int(m.height) != height)
            continue;
        if (!best || (m.preferred && !best->preferred) || (m.preferred == best->preferred && m.refresh > best->refresh))
            best = &m;
    }
    if (!best)
        return;
    auto &c = m_layout.outputs[row];
    c.width = best->width;
    c.height = best->height;
    c.refresh = best->refresh;
    // A scale the new size does not offer: the largest it does
    const QList<double> scales = offeredScales(width, height);
    if (!scales.contains(c.scale))
        c.scale = std::min(c.scale, scales.last());
    changed(row);
}

void DisplayLayout::setRefresh(int row, int refresh)
{
    if (!output(row))
        return;
    m_layout.outputs[row].refresh = quint32(refresh);
    changed(row);
}

void DisplayLayout::setScale(int row, double scale)
{
    if (!output(row) || scale < 0.5 || scale > 4)
        return;
    m_layout.outputs[row].scale = scale;
    changed(row);
}

void DisplayLayout::setTransform(int row, int transform)
{
    if (!output(row) || transform < 0 || transform > 7)
        return;
    m_layout.outputs[row].transform = transform;
    changed(row);
}

void DisplayLayout::setEnabled(int row, bool enabled)
{
    if (!output(row))
        return;
    auto &outputs = m_layout.outputs;
    // At least one screen stays on
    if (!enabled && std::count_if(outputs.begin(), outputs.end(), [](const OutputConfigInfo &c) { return c.enabled; }) <= 1)
        return;
    outputs[row].enabled = enabled;
    // Turned on: to the right of the others
    if (enabled)
        outputs[row].x = bounds().right() + 1;
    // The primary screen off: the first one on is primary
    if (!enabled && outputs.at(row).id == m_layout.primary) {
        for (const auto &c : outputs) {
            if (c.enabled) {
                m_layout.primary = c.id;
                break;
            }
        }
    }
    changed(row);
}

void DisplayLayout::setPrimary(int row)
{
    if (!output(row) || !m_layout.outputs.at(row).enabled)
        return;
    m_layout.primary = m_layout.outputs.at(row).id;
    changed(row);
}

void DisplayLayout::setBusy(bool busy)
{
    if (m_busy == busy)
        return;
    m_busy = busy;
    Q_EMIT busyChanged();
}

void DisplayLayout::setConfirming(bool confirming)
{
    if (confirming) {
        m_secondsLeft = confirmSeconds();
        Q_EMIT secondsLeftChanged();
        m_countdown.start();
    } else {
        m_countdown.stop();
    }
    if (m_confirming == confirming)
        return;
    m_confirming = confirming;
    Q_EMIT confirmingChanged();
}

void DisplayLayout::setError(const QString &error)
{
    if (m_error == error)
        return;
    m_error = error;
    Q_EMIT errorChanged();
}

void DisplayLayout::send(const LayoutInfo &layout, bool confirm)
{
    setBusy(true);
    DisplaysConnection::instance()->apply(layout, false, [this, confirm](Error error, const QString &message) {
        setBusy(false);
        if (error != Error::None) {
            setError(message.isEmpty() ? QStringLiteral("refused") : message);
            setConfirming(false);
            return;
        }
        setConfirming(confirm);
        if (!confirm)
            reset();
    });
}

void DisplayLayout::apply()
{
    if (m_busy || m_confirming || !dirty())
        return;
    m_before = currentLayout(m_base);
    send(m_layout, true);
}

void DisplayLayout::keep()
{
    if (!m_confirming)
        return;
    setConfirming(false);
    reset();
}

void DisplayLayout::restore()
{
    if (!m_confirming)
        return;
    setConfirming(false);
    send(m_before, false);
}

} // namespace MaiaDisplays
