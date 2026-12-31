#include "include/ui/widget/ConnectionModeControl.hpp"
#include "include/ui/utils/MotionPrefs.h"

#include <QPainter>
#include <QStyleOptionButton>

namespace {
    constexpr int inset = 10;
    constexpr int gap = 7;
    constexpr int glyphWidth = 16;
    constexpr int trackWidth = 32;
    constexpr int trackHeight = 18;
    constexpr int thumbSize = 14;

    QColor shade(QColor foreground, const QColor &background, int opacity) {
        return QColor::fromRgb(
            (foreground.red() * opacity + background.red() * (100 - opacity)) / 100,
            (foreground.green() * opacity + background.green() * (100 - opacity)) / 100,
            (foreground.blue() * opacity + background.blue() * (100 - opacity)) / 100);
    }

    QRect centered(int x, int centerY, int w, int h) {
        return {x, centerY - h / 2, w, h};
    }
}

ConnectionModeControl::ConnectionModeControl(QWidget *parent) : QCheckBox(parent) {
    setSizePolicy(QSizePolicy::Minimum, QSizePolicy::Fixed);
    setCursor(Qt::PointingHandCursor);
    setAttribute(Qt::WA_Hover);
    slide.setEasingCurve(QEasingCurve::OutCubic);
    connect(&slide, &QVariantAnimation::valueChanged, this, [this](const QVariant &v) {
        position = v.toReal();
        update();
    });
    connect(this, &QCheckBox::toggled, this, [this](bool on) {
        slide.stop();
        const qreal target = on ? 1.0 : 0.0;
        if (!isVisible() || window()->isMinimized() || !MotionPrefs::enabled()) {
            position = target;
            update();
            return;
        }
        slide.setDuration(qMax(65, qRound(165 * qAbs(target - position))));
        slide.setStartValue(position);
        slide.setEndValue(target);
        slide.start();
    });
}

void ConnectionModeControl::hideEvent(QHideEvent *event) {
    slide.stop();
    position = isChecked() ? 1.0 : 0.0;
    QCheckBox::hideEvent(event);
}

QSize ConnectionModeControl::sizeHint() const {
    const int labelWidth = fontMetrics().size(Qt::TextShowMnemonic, text()).width();
    return {2 * inset + glyphWidth + 2 * gap + labelWidth + trackWidth, qMax(34, fontMetrics().height() + 12)};
}

QSize ConnectionModeControl::minimumSizeHint() const {
    return sizeHint();
}

bool ConnectionModeControl::hitButton(const QPoint &position) const {
    return rect().contains(position);
}

void ConnectionModeControl::paintEvent(QPaintEvent *) {
    QStyleOptionButton state;
    initStyleOption(&state);
    const auto group = isEnabled() ? QPalette::Active : QPalette::Disabled;
    const auto textColor = state.palette.color(group, QPalette::ButtonText);
    const auto surface = state.palette.color(group, QPalette::Button);
    const auto accent = state.palette.color(group, QPalette::Link);
    const qreal amount = slide.state() == QAbstractAnimation::Running ? position : (isChecked() ? 1.0 : 0.0);
    const bool hovered = isEnabled() && state.state.testFlag(QStyle::State_MouseOver);
    const QColor fill = shade(accent, shade(textColor, surface, isDown() ? 12 : hovered ? 6 : 0), qRound(9 * amount));

    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setBrush(fill);
    const QColor outline = hasFocus() ? accent : shade(accent, shade(textColor, surface, hovered ? 30 : 16), qRound(45 * amount));
    painter.setPen(QPen(outline, hasFocus() ? 2 : 1));
    painter.drawRoundedRect(QRectF(rect()).adjusted(1, 1, -1, -1), 8, 8);

    const auto visual = [&](const QRect &logical) { return QStyle::visualRect(layoutDirection(), rect(), logical); };
    const int centerY = height() / 2;
    icon().paint(&painter, visual(centered(inset, centerY, glyphWidth, glyphWidth)), Qt::AlignCenter,
                 isEnabled() ? QIcon::Normal : QIcon::Disabled);

    const int textStart = inset + glyphWidth + gap;
    const int trackStart = width() - inset - trackWidth;
    const auto label = visual(centered(textStart, centerY, trackStart - gap - textStart, fontMetrics().height()));
    painter.setPen(textColor);
    painter.drawText(label, QStyle::visualAlignment(layoutDirection(), Qt::AlignLeft | Qt::AlignVCenter)
                                | Qt::TextShowMnemonic | Qt::TextSingleLine, text());

    const auto track = visual(centered(trackStart, centerY, trackWidth, trackHeight));
    painter.setPen(Qt::NoPen);
    painter.setBrush(shade(accent, shade(textColor, surface, 37), qRound(amount * 100)));
    painter.drawRoundedRect(track, trackHeight / 2, trackHeight / 2);

    const qreal travel = trackWidth - thumbSize - 4;
    const qreal x = track.left() + 2 + travel * (isRightToLeft() ? 1 - amount : amount);
    const int size = isDown() ? thumbSize - 2 : thumbSize;
    const QPointF center(x + thumbSize / 2., centerY);
    painter.setBrush(QColor(0, 0, 0, 45));
    painter.drawEllipse(center + QPointF(0, 0.8), size / 2., size / 2.);
    painter.setBrush(isEnabled() ? Qt::white : state.palette.color(group, QPalette::Window));
    painter.drawEllipse(center, size / 2., size / 2.);
}
