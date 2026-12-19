#pragma once

#include <QWidget>

class QPropertyAnimation;

// Header connection indicator with lightweight live motion: an expanding amber ring while connecting
// and a soft breathing green halo while a profile runs. It paints itself, is 18x18, and stops its
// animation whenever it is hidden (tray/minimised) or the connection state is idle.
class StatusDot final : public QWidget {
    Q_OBJECT
    Q_PROPERTY(qreal phase READ phase WRITE setPhase)

public:
    explicit StatusDot(QWidget *parent = nullptr);

    void setState(bool running, bool working);
    // Paused while the window is hidden or minimised so no animation timer runs in the tray.
    void setMotionEnabled(bool enabled);
    [[nodiscard]] bool isRunning() const { return m_running; }
    [[nodiscard]] bool isWorking() const { return m_working; }

    [[nodiscard]] qreal phase() const { return m_phase; }
    void setPhase(qreal value);

    [[nodiscard]] QSize sizeHint() const override { return {18, 18}; }
    [[nodiscard]] QSize minimumSizeHint() const override { return {18, 18}; }

protected:
    void paintEvent(QPaintEvent *event) override;
    void showEvent(QShowEvent *event) override;
    void hideEvent(QHideEvent *event) override;
    void changeEvent(QEvent *event) override;

private:
    void syncAnimation();
    [[nodiscard]] bool lightPalette() const;
    [[nodiscard]] QColor accentColor() const;

    bool m_running = false;
    bool m_working = false;
    bool m_shown = false;
    bool m_motionEnabled = true;
    qreal m_phase = 0.0;
    QPropertyAnimation *m_anim = nullptr;
};
