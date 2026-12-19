#pragma once

#include <QAbstractAnimation>
#include <QColor>
#include <QEasingCurve>
#include <QGraphicsOpacityEffect>
#include <QPointer>
#include <QPropertyAnimation>
#include <QTimer>
#include <QWidget>

// Lightweight "Live Motion" helpers shared by the window and dialogs.
// Only opacity is animated, for short durations, and every graphics effect is removed as soon as
// its animation ends so normal native painting resumes. The looping status pulse lives in its own
// 18px widget and stops while hidden.
namespace Motion {
    inline constexpr int kFastMs = 120;
    inline constexpr int kNormalMs = 180;
    inline constexpr int kStaggerMs = 45;

    inline void fadeIn(QWidget *widget, int durationMs = kNormalMs, qreal from = 0.0, int delayMs = 0) {
        if (widget == nullptr) return;
        const auto start = [widget, durationMs, from] {
            auto *effect = new QGraphicsOpacityEffect(widget);
            effect->setOpacity(from);
            widget->setGraphicsEffect(effect);
            // Parented to the effect, so a newer fade replacing the effect also cleans up this animation.
            auto *anim = new QPropertyAnimation(effect, "opacity", effect);
            anim->setDuration(durationMs);
            anim->setStartValue(from);
            anim->setEndValue(1.0);
            anim->setEasingCurve(QEasingCurve::OutCubic);
            const QPointer<QWidget> guard(widget);
            const QPointer<QGraphicsOpacityEffect> effectGuard(effect);
            QObject::connect(anim, &QPropertyAnimation::finished, widget, [guard, effectGuard] {
                // Deferred: let the animation stop before its effect is deleted, and leave a newer fade alone.
                QTimer::singleShot(0, [guard, effectGuard] {
                    if (guard && effectGuard && guard->graphicsEffect() == effectGuard.data()) guard->setGraphicsEffect(nullptr);
                });
            });
            anim->start(QAbstractAnimation::DeleteWhenStopped);
        };
        if (delayMs > 0) QTimer::singleShot(delayMs, widget, start);
        else start();
    }

    // Theme-change wash: a solid overlay in the new background colour fades out while the new theme
    // paints underneath. Removed with its overlay, so no effect stays on the window.
    inline void wash(QWidget *host, const QColor &color, int durationMs = 170) {
        if (host == nullptr || !host->isVisible() || !color.isValid()) return;
        auto *overlay = new QWidget(host);
        overlay->setAttribute(Qt::WA_TransparentForMouseEvents);
        overlay->setAttribute(Qt::WA_StyledBackground, true);
        overlay->setAutoFillBackground(false);
        overlay->setStyleSheet(QStringLiteral("background-color: %1;").arg(color.name()));
        overlay->setGeometry(host->rect());
        overlay->show();
        overlay->raise();
        auto *effect = new QGraphicsOpacityEffect(overlay);
        effect->setOpacity(0.85);
        overlay->setGraphicsEffect(effect);
        auto *anim = new QPropertyAnimation(effect, "opacity", overlay);
        anim->setDuration(durationMs);
        anim->setStartValue(0.85);
        anim->setEndValue(0.0);
        anim->setEasingCurve(QEasingCurve::OutCubic);
        QObject::connect(anim, &QPropertyAnimation::finished, overlay, &QObject::deleteLater);
        anim->start(QAbstractAnimation::DeleteWhenStopped);
    }
}
