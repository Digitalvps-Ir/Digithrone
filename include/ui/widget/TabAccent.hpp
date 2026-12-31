#pragma once

#include "include/ui/utils/MotionPrefs.h"
#include <QEvent>
#include <QPainter>
#include <QTabBar>
#include <QVariantAnimation>

// Animate a two-pixel marker instead of compositing the whole table on each tab change.
class TabAccent final : public QWidget {
    QTabBar *bar;
    QVariantAnimation glide;
    QRect destination;

    QRect currentRect() const {
        const int i = bar->currentIndex();
        if (i < 0 || !bar->isTabVisible(i)) return {};
        const QRect tab = bar->tabRect(i);
        const int w = qMin(42, tab.width() - 12);
        if (w < 4 || tab.bottom() < 2) return {};
        return {tab.center().x() - w / 2, tab.bottom() - 2, w, 2};
    }

    void place(bool animate) {
        const QRect target = currentRect();
        if (target == destination) return;
        const bool canSlide = animate && isVisible() && !window()->isMinimized() &&
                              !destination.isEmpty() && !target.isEmpty() &&
                              bar->rect().contains(geometry()) && bar->rect().contains(target) &&
                              MotionPrefs::enabled();
        destination = target;
        glide.stop();
        if (!canSlide) {
            setGeometry(target);
            return;
        }
        glide.setStartValue(geometry());
        glide.setEndValue(target);
        glide.start();
    }

protected:
    bool eventFilter(QObject *watched, QEvent *event) override {
        if (watched == bar) {
            if (event->type() == QEvent::Hide) {
                glide.stop();
                setGeometry(destination);
            } else if (event->type() == QEvent::Paint || event->type() == QEvent::Show ||
                       event->type() == QEvent::Resize || event->type() == QEvent::LayoutDirectionChange) {
                place(false);
            }
        }
        return false;
    }
    void paintEvent(QPaintEvent *) override {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        p.setPen(Qt::NoPen);
        p.setBrush(palette().color(QPalette::Link));
        p.drawRoundedRect(QRectF(rect()), 1, 1);
    }
public:
    explicit TabAccent(QTabBar *parent) : QWidget(parent), bar(parent) {
        setAttribute(Qt::WA_TransparentForMouseEvents);
        setFocusPolicy(Qt::NoFocus);
        setGeometry(QRect());
        glide.setDuration(180);
        glide.setEasingCurve(QEasingCurve::OutCubic);
        connect(&glide, &QVariantAnimation::valueChanged, this, [this](const QVariant &v) {
            setGeometry(v.toRect());
        });
        connect(bar, &QTabBar::currentChanged, this, [this] { place(true); });
        bar->installEventFilter(this);
        place(false);
        show();
        lower(); // scroll arrows and tab close buttons remain above the marker
    }
};
