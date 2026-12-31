#include "include/ui/widget/StatusDot.hpp"
#include "include/ui/utils/MotionPrefs.h"

#include <cmath>

#include <QBrush>
#include <QEvent>
#include <QPainter>
#include <QPalette>
#include <QPen>
#include <QPropertyAnimation>

StatusDot::StatusDot(QWidget *parent) : QWidget(parent) {
    setFixedSize(18, 18);
    setAttribute(Qt::WA_TransparentForMouseEvents);
    setFocusPolicy(Qt::NoFocus);
    m_anim = new QPropertyAnimation(this, "phase", this);
    m_anim->setStartValue(0.0);
    m_anim->setEndValue(1.0);
    m_anim->setLoopCount(-1);
    syncAnimation();
}

void StatusDot::setPhase(qreal value) {
    m_phase = value;
    update();
}

void StatusDot::setState(bool running, bool working) {
    if (m_running == running && m_working == working) return;
    m_running = running;
    m_working = working;
    syncAnimation();
    update();
}

void StatusDot::setMotionEnabled(bool enabled) {
    if (m_motionEnabled == enabled) return;
    m_motionEnabled = enabled;
    syncAnimation();
}

bool StatusDot::lightPalette() const {
    return palette().color(QPalette::Window).lightnessF() > 0.5;
}

QColor StatusDot::accentColor() const {
    if (m_working) return lightPalette() ? QColor(0xD9, 0x77, 0x06) : QColor(0xF5, 0x9E, 0x0B);
    return lightPalette() ? QColor(0x16, 0xA3, 0x4A) : QColor(0x22, 0xC5, 0x5E);
}

void StatusDot::syncAnimation() {
    const bool active = m_motionEnabled && m_shown && (m_running || m_working) && MotionPrefs::enabled();
    if (!active) {
        if (m_anim->state() != QAbstractAnimation::Stopped) m_anim->stop();
        if (m_phase != 0.0) {
            m_phase = 0.0;
            update();
        }
        return;
    }
    // Keep motion continuous only while connecting. A confirmed connection settles.
    m_anim->stop();
    m_anim->setLoopCount(m_working ? -1 : 1);
    m_anim->setDuration(m_working ? 960 : 780);
    m_anim->setEasingCurve(m_working ? QEasingCurve::Linear : QEasingCurve::InOutSine);
    m_anim->start();
}

void StatusDot::paintEvent(QPaintEvent *) {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing, true);
    const QPointF center(width() / 2.0, height() / 2.0);
    const QColor accent = accentColor();
    constexpr qreal kPi = 3.14159265358979323846;

    if (m_working) {
        // Expanding, fading ring.
        const qreal t = qBound(0.0, m_phase, 1.0);
        const qreal radius = 4.5 + 4.2 * t;
        QColor ring = accent;
        ring.setAlphaF(0.55 * (1.0 - t));
        painter.setPen(QPen(ring, 1.4));
        painter.setBrush(Qt::NoBrush);
        painter.drawEllipse(center, radius, radius);
    } else if (m_running) {
        // Breathing halo: slow rise and fall, with a faint steady rim so it stays readable at 0 phase.
        const qreal breath = 0.5 - 0.5 * std::cos(2.0 * kPi * m_phase);
        QColor halo = accent;
        halo.setAlphaF(0.14 + 0.18 * breath);
        painter.setPen(Qt::NoPen);
        painter.setBrush(halo);
        const qreal haloRadius = 6.4 + 1.3 * breath;
        painter.drawEllipse(center, haloRadius, haloRadius);
        QColor rim = accent;
        rim.setAlphaF(0.30 + 0.20 * breath);
        painter.setPen(QPen(rim, 1.0));
        painter.setBrush(Qt::NoBrush);
        painter.drawEllipse(center, 4.2, 4.2);
    }

    const QColor core = (m_running || m_working) ? accent : (lightPalette() ? QColor(0xA1, 0xA1, 0xAA) : QColor(0x52, 0x52, 0x5B));
    painter.setPen(Qt::NoPen);
    painter.setBrush(core);
    painter.drawEllipse(center, 4.0, 4.0);
}

void StatusDot::showEvent(QShowEvent *event) {
    QWidget::showEvent(event);
    m_shown = true;
    syncAnimation();
}

void StatusDot::hideEvent(QHideEvent *event) {
    m_shown = false;
    syncAnimation();
    QWidget::hideEvent(event);
}

void StatusDot::changeEvent(QEvent *event) {
    if (event->type() == QEvent::PaletteChange || event->type() == QEvent::StyleChange) update();
    QWidget::changeEvent(event);
}
