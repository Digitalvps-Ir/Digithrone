#include "include/ui/widget/ConnectionModeControl.hpp"

#include <QPainter>
#include <QStyleOptionButton>

namespace {
    constexpr int inset = 14;
    constexpr int gap = 10;
    constexpr int glyphWidth = 20;
    constexpr int trackWidth = 42;
    constexpr int trackHeight = 23;
    constexpr int thumbSize = 17;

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
}

QSize ConnectionModeControl::sizeHint() const {
    const int labelWidth = fontMetrics().size(Qt::TextShowMnemonic, text()).width();
    return {2 * inset + glyphWidth + 2 * gap + labelWidth + trackWidth, qMax(52, fontMetrics().height() + 24)};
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
    const bool checked = isChecked();
    const bool hovered = isEnabled() && state.state.testFlag(QStyle::State_MouseOver);
    const QColor fill = shade(checked ? accent : textColor, surface, isDown() ? 22 : hovered ? 13 : checked ? 10 : 0);

    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setBrush(fill);
    const QColor outline = hasFocus() ? accent : checked ? accent : shade(textColor, surface, 24);
    painter.setPen(QPen(outline, hasFocus() ? 2 : 1));
    painter.drawRoundedRect(QRectF(rect()).adjusted(1, 1, -1, -1), 12, 12);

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
    painter.setBrush(checked ? accent : shade(textColor, surface, 27));
    painter.drawRoundedRect(track, trackHeight / 2, trackHeight / 2);

    const int thumbX = trackStart + (checked ? trackWidth - thumbSize - 3 : 3);
    painter.setBrush(checked ? state.palette.color(group, QPalette::Window) : textColor);
    painter.drawEllipse(visual(centered(thumbX, centerY, thumbSize, thumbSize)));
}
