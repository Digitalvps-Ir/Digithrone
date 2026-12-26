#include "include/ui/utils/ProfilesTableVerticalHeader.h"
#include "include/ui/utils/ProfilesFilterProxyModel.h"
#include "include/ui/utils/ProfilesTableModel.h"
#include "include/ui/utils/ProfilesTableMotion.h"
#include "include/ui/setting/ThemeManager.hpp"
#include <QFontMetrics>
#include <QIcon>
#include <QItemSelectionModel>
#include <QLinearGradient>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPixmap>
#include <QTableView>

namespace {
    QColor blendColor(const QColor &from, const QColor &to, qreal amount) {
        const qreal keep = 1.0 - amount;
        return QColor::fromRgbF(from.redF() * keep + to.redF() * amount,
                                from.greenF() * keep + to.greenF() * amount,
                                from.blueF() * keep + to.blueF() * amount,
                                from.alphaF() * keep + to.alphaF() * amount);
    }
}

ProfilesTableVerticalHeader::ProfilesTableVerticalHeader(QWidget *parent)
    : QHeaderView(Qt::Vertical, parent) {
    setSectionsClickable(true);
    setMouseTracking(true);
    setDefaultAlignment(Qt::AlignCenter);
}

void ProfilesTableVerticalHeader::setProfilesModel(ProfilesTableModel *model, ProfilesFilterProxyModel *proxy) {
    if (m_model == model && m_proxy == proxy) return;
    if (m_model) disconnect(m_model, nullptr, this, nullptr);
    if (m_proxy) disconnect(m_proxy, nullptr, this, nullptr);
    m_model = model;
    m_proxy = proxy;
    if (m_model) {
        connect(m_model, &ProfilesTableModel::dataChanged, this, [this](const QModelIndex &topLeft, const QModelIndex &bottomRight) {
            for (int r = topLeft.row(); r <= bottomRight.row(); ++r) {
                const int section = m_proxy ? m_proxy->toProxyRow(r) : r;
                if (section >= 0) updateSection(section);
            }
        });
        connect(m_model, &ProfilesTableModel::modelReset, this, [this]() {
            updateWidthFromRowCount();
            update();
        });
    }
    if (m_proxy) {
        connect(m_proxy, &QAbstractItemModel::rowsInserted, this, [this] { update(); });
        connect(m_proxy, &QAbstractItemModel::rowsRemoved, this, [this] { update(); });
    }
    updateWidthFromRowCount();
    update();
}

void ProfilesTableVerticalHeader::updateWidthFromRowCount() {
    const QFontMetrics fm(font());
    int rows = m_model ? m_model->rowCount() : 0;
    const QString maxNum = (rows <= 0) ? QStringLiteral("1") : QString::number(rows);
    // Keep the row rail narrow while leaving room for long row numbers and a pin.
    int w = qMax(34, fm.horizontalAdvance(maxNum) + 18);
    if (m_pinnedVisible) w += 14;
    setMinimumWidth(w);
    setMaximumWidth(w);
}

bool ProfilesTableVerticalHeader::setPinnedVisible(bool visible) {
    if (m_pinnedVisible == visible) return false;
    m_pinnedVisible = visible;
    updateWidthFromRowCount();
    updateGeometry();
    update();
    return true;
}

void ProfilesTableVerticalHeader::setHoveredSection(int section) {
    if (m_hoveredSection == section) return;
    const int previous = m_hoveredSection;
    m_hoveredSection = section;
    if (previous >= 0) updateSection(previous);
    if (m_hoveredSection >= 0) updateSection(m_hoveredSection);
}

void ProfilesTableVerticalHeader::mouseMoveEvent(QMouseEvent *event) {
    const int section = logicalIndexAt(event->position().toPoint());
    setHoveredSection(section >= 0 && section < count() ? section : -1);
    QHeaderView::mouseMoveEvent(event);
}

void ProfilesTableVerticalHeader::leaveEvent(QEvent *event) {
    setHoveredSection(-1);
    QHeaderView::leaveEvent(event);
}

void ProfilesTableVerticalHeader::paintSection(QPainter *painter, const QRect &rect, int logicalIndex) const {
    if (m_motion != nullptr && m_motion->paintsHeader()) {
        paintMovingSection(painter, rect, logicalIndex);
        return;
    }
    const int sourceRow = m_proxy ? m_proxy->toSourceRow(logicalIndex) : logicalIndex;
    const ThemeTokens &tokens = themeManager()->tokens;
    const bool running = m_model && m_model->isStartedRow(sourceRow);
    const bool pinned = m_model && m_model->isPinnedRow(sourceRow);
    const bool light = tokens.surface.lightnessF() > 0.5;
    const bool rtl = layoutDirection() == Qt::RightToLeft;
    auto *view = qobject_cast<QTableView *>(parentWidget());
    const bool selected = view != nullptr && view->selectionModel() != nullptr
                          && view->selectionModel()->isRowSelected(logicalIndex, QModelIndex());
    const bool hovered = m_hoveredSection == logicalIndex;

    // The rail is slightly darker than the table surface; never palette() roles, which a stylesheet can leave black.
    const QColor rail = blendColor(tokens.surface, tokens.onSurface, light ? 0.045 : 0.075);
    const QColor divider = blendColor(tokens.surface, tokens.onSurface, light ? 0.12 : 0.18);
    const QColor mutedInk = blendColor(rail, tokens.onSurface, light ? 0.50 : 0.58);
    const QColor accent = tokens.accent.isValid() ? tokens.accent : tokens.runningMark;
    const QColor runBase = tokens.runningMark.isValid() ? tokens.runningMark : accent;
    const QColor runInk = tokens.onRunningMark.isValid() ? tokens.onRunningMark : (light ? QColor(0xFF, 0xFF, 0xFF) : QColor(0x09, 0x09, 0x0B));

    painter->save();
    painter->setRenderHint(QPainter::Antialiasing, true);
    painter->fillRect(rect, rail);

    if (selected || hovered) {
        QColor tint = accent;
        tint.setAlphaF(selected ? 0.10 : 0.05);
        painter->fillRect(rect, tint);
    }

    // A hairline on the table side separates the rail from the content without the old hard palette border.
    const int dividerX = rtl ? rect.left() : rect.right();
    painter->setRenderHint(QPainter::Antialiasing, false);
    painter->fillRect(QRect(dividerX, rect.top(), 1, rect.height()), divider);
    painter->setRenderHint(QPainter::Antialiasing, true);

    const int reserve = m_pinnedVisible ? 14 : 0;
    const int inset = 3;
    QRect labelRect = rect;
    if (rtl) {
        labelRect.setLeft(rect.left() + inset);
        labelRect.setRight(rect.right() - reserve - inset);
    } else {
        labelRect.setLeft(rect.left() + reserve + inset);
        labelRect.setRight(rect.right() - inset);
    }

    if (pinned && m_pinnedVisible) {
        const int badgeSide = 13;
        const int badgeX = rtl ? rect.right() - badgeSide - 2 : rect.left() + 2;
        const QRectF badge(badgeX, rect.center().y() - badgeSide / 2.0 + 0.5, badgeSide, badgeSide);
        QColor badgeFill = tokens.success;
        badgeFill.setAlphaF(0.15);
        QColor badgeBorder = tokens.success;
        badgeBorder.setAlphaF(0.30);
        painter->setPen(QPen(badgeBorder, 1));
        painter->setBrush(badgeFill);
        painter->drawRoundedRect(badge.adjusted(0.5, 0.5, -0.5, -0.5), 5, 5);

        const int iconSide = 9;
        const QRect iconRect(qRound(badge.center().x() - iconSide / 2.0), qRound(badge.center().y() - iconSide / 2.0), iconSide, iconSide);
        QPixmap pin = QIcon(QStringLiteral(":/motion/pin.png")).pixmap(QSize(iconSide, iconSide), devicePixelRatioF());
        QPainter tint(&pin);
        tint.setCompositionMode(QPainter::CompositionMode_SourceIn);
        tint.fillRect(pin.rect(), tokens.success);
        tint.end();
        painter->drawPixmap(iconRect, pin);
    }

    if (running) {
        // Running profile: a soft rose pill with a crisp white check, lifted off the calm rail.
        const QRectF pill = QRectF(rect).adjusted(4.0, 4.0, -4.0, -4.0);
        QLinearGradient gradient(pill.topLeft(), pill.bottomRight());
        gradient.setColorAt(0.0, runBase.lighter(108));
        gradient.setColorAt(1.0, runBase.darker(112));
        painter->setPen(Qt::NoPen);
        painter->setBrush(gradient);
        painter->drawRoundedRect(pill, 9, 9);

        const QPointF center = pill.center();
        QPainterPath check;
        check.moveTo(center.x() - 4.2, center.y() + 0.2);
        check.lineTo(center.x() - 1.2, center.y() + 3.2);
        check.lineTo(center.x() + 4.4, center.y() - 3.4);
        QPen checkPen(runInk, 2.0);
        checkPen.setCapStyle(Qt::RoundCap);
        checkPen.setJoinStyle(Qt::RoundJoin);
        painter->setPen(checkPen);
        painter->setBrush(Qt::NoBrush);
        painter->drawPath(check);
    } else {
        painter->setFont(font());
        QColor ink = mutedInk;
        if (selected) ink = accent;
        painter->setPen(ink);
        const QString text = QString::number(logicalIndex + 1);
        painter->drawText(labelRect, Qt::AlignCenter, text);
    }

    const QAbstractItemModel *rows = m_proxy ? static_cast<QAbstractItemModel *>(m_proxy) : m_model;
    if (rows != nullptr && ProfilesTableModel::endsPinnedBlock(rows->index(logicalIndex, 0))) {
        QColor line = tokens.muted;
        line.setAlphaF(0.55);
        painter->fillRect(QRect(rect.left() + 4, rect.bottom() - 1, rect.width() - 8, 2), line);
    }
    painter->restore();
}

// paintSection plus the motion layers: the fading ✓ or the drawn check, the rail, the connecting spinner.
void ProfilesTableVerticalHeader::paintMovingSection(QPainter *painter, const QRect &rect, int logicalIndex) const {
    const int sourceRow = m_proxy ? m_proxy->toSourceRow(logicalIndex) : logicalIndex;
    const ThemeTokens &tokens = themeManager()->tokens;
    const int id = m_model ? m_model->profileIdAt(sourceRow) : -1;
    const bool refined = m_motion->refined();
    const qreal look = id >= 0 ? m_motion->runningLook(id, m_model->isStartedRow(sourceRow)) : 0;
    // Classic on a stylesheet theme fills the running row's cell; the fill fades with the look.
    const qreal mark = !refined && tokens.runningMark.isValid() ? look : 0;
    const QColor ink = ProfilesTableMotion::mixed(palette().color(foregroundRole()), tokens.onRunningMark, mark);
    painter->save();
    painter->fillRect(rect, ProfilesTableMotion::mixed(palette().color(QPalette::Button), tokens.runningMark, mark));
    if (refined) m_motion->paintRail(painter, rect);
    const int pinWidth = m_pinnedVisible ? fontMetrics().height() + 6 : 0;
    if (m_pinnedVisible && m_model && m_model->isPinnedRow(sourceRow)) {
        const int side = fontMetrics().height();
        const QRect iconRect(rect.left() + 3, rect.center().y() - side / 2, side, side);
        QPixmap pin = QIcon(QStringLiteral(":/icon/material/keep.png")).pixmap(iconRect.size(), devicePixelRatioF());
        QPainter tint(&pin);
        tint.setCompositionMode(QPainter::CompositionMode_SourceIn);
        tint.fillRect(pin.rect(), mark > 0.5 ? tokens.onRunningMark : tokens.accent);
        tint.end();
        painter->drawPixmap(iconRect, pin);
    }
    if (rect.width() > 1) {
        painter->setPen(palette().color(QPalette::Mid));
        painter->drawLine(rect.topRight(), rect.bottomRight());
    }
    const QRect textRect = rect.adjusted(pinWidth, 0, 0, 0);
    const QString number = QString::number(logicalIndex + 1) + QStringLiteral("  ");
    if (m_motion->isConnecting(id)) {
        ProfilesTableMotion::paintSpinner(painter, QPointF(textRect.center().x() + 0.5, rect.center().y() + 0.5), m_motion->spinnerAngle(),
                                          ProfilesTableMotion::kConnectingColor);
    } else if (refined) {
        if (look < 1) {
            painter->setPen(ProfilesTableMotion::withAlpha(ink, ink.alphaF() * (1 - look)));
            painter->drawText(textRect, Qt::AlignCenter, number);
        }
        const qreal side = fontMetrics().height() * 0.62;
        const QPointF center = QRectF(textRect).center();
        ProfilesTableMotion::paintCheck(painter, QRectF(center.x() - side / 2, center.y() - side * 0.38, side, side * 0.76), look, tokens.accent);
    } else {
        if (look < 1) {
            painter->setPen(ProfilesTableMotion::withAlpha(ink, ink.alphaF() * (1 - look)));
            painter->drawText(textRect, Qt::AlignCenter, number);
        }
        if (look > 0) {
            painter->setPen(ProfilesTableMotion::withAlpha(ink, ink.alphaF() * look));
            painter->drawText(textRect, Qt::AlignCenter, QStringLiteral("✓"));
        }
    }
    const QAbstractItemModel *rows = m_proxy ? static_cast<QAbstractItemModel *>(m_proxy) : m_model;
    if (rows != nullptr && ProfilesTableModel::endsPinnedBlock(rows->index(logicalIndex, 0))) {
        painter->fillRect(QRect(rect.left(), rect.bottom() - 1, rect.width(), 2), tokens.muted);
    }
    painter->restore();
}
