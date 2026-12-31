#include "include/ui/widget/StartStopButton.hpp"

#include <QConicalGradient>
#include <QContextMenuEvent>
#include <QEvent>
#include <QPainter>
#include <QPixmap>
#include <QPropertyAnimation>
#include <QRadialGradient>
#include <QStyle>
#include <QStyleOptionToolButton>

#include "include/sys/KillSwitch.hpp"
#include "include/ui/utils/ThemedIcon.hpp"
#include "include/ui/utils/MotionPrefs.h"

StartStopButton::StartStopButton(QWidget *parent) : QToolButton(parent) {
    setFocusPolicy(Qt::StrongFocus);
    setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
    m_ringColor = idleRingColor();

    m_morphAnim = new QPropertyAnimation(this, "morph", this);
    m_dimAnim = new QPropertyAnimation(this, "dim", this);
    m_pressAnim = new QPropertyAnimation(this, "press", this);
    m_ringColorAnim = new QPropertyAnimation(this, "ringColor", this);

    m_spinAnim = new QPropertyAnimation(this, "spin", this);
    m_spinAnim->setStartValue(0.0);
    m_spinAnim->setEndValue(360.0);
    m_spinAnim->setDuration(900);
    m_spinAnim->setLoopCount(-1);
    m_spinAnim->setEasingCurve(QEasingCurve::Linear);
    // Animations can be turned off mid-spin; stop at the next lap.
    connect(m_spinAnim, &QAbstractAnimation::currentLoopChanged, this, [this] {
        if (!MotionPrefs::enabled()) updateLoops();
    });

    connect(this, &QAbstractButton::pressed, this, [this] { animate(m_pressAnim, 1.0, 110); });
    connect(this, &QAbstractButton::released, this, [this] { animate(m_pressAnim, 0.0, 160); });

    m_state = State::Disabled;
    applyState(false);
}

QSize StartStopButton::sizeHint() const {
    return {36, 36};
}

void StartStopButton::setState(State s) {
    if (s == m_state) return;
    m_state = s;
    applyState(true);
}

void StartStopButton::setMode(Mode m) {
    if (m == m_mode) return;
    m_mode = m;
    if (m_state == State::Running) animate(m_ringColorAnim, targetRingColor(), 320);
}

void StartStopButton::setLock(Lock l) {
    if (l == m_lock) return;
    m_lock = l;
    updateToolTip();
    update();
}

void StartStopButton::updateToolTip() {
    QString accessible;
    QString tip;
    switch (m_state) {
        case State::Disabled: accessible = tr("Start"); tip = tr("Select a profile to start"); break;
        case State::Idle: accessible = tip = tr("Start"); break;
        case State::Connecting: accessible = tr("Connecting"); tip = tr("Connecting… click to stop"); break;
        case State::Running: accessible = tip = tr("Stop"); break;
        case State::Disconnecting: accessible = tr("Stopping"); tip = tr("Stopping…"); break;
    }
    setAccessibleName(tip);
    switch (m_lock) {
        case Lock::Hidden: break;
        case Lock::Pending: tip += "\n" + tr("Kill switch: starting…"); break;
        case Lock::Blocking: tip += "\n" + tr("Kill switch: most traffic blocked while Tun is off"); break;
        case Lock::Passing: tip += "\n" + tr("Kill switch: on"); break;
        case Lock::Fault:
            tip += "\n" + (Sys::KillSwitch::instance()->failedForIdentity() ? tr("Kill switch is blocking traffic") : tr("Kill switch is not active"));
            break;
    }
    setToolTip(tip);
    setAccessibleName(accessible);
    setAccessibleDescription(tip);
}

void StartStopButton::applyState(bool animated) {
    const bool interactive = (m_state == State::Idle || m_state == State::Running || m_state == State::Connecting);
    setEnabled(interactive);
    setCursor(interactive ? Qt::PointingHandCursor : Qt::ArrowCursor);

    updateToolTip();

    const qreal morphTarget = (m_state == State::Idle || m_state == State::Disabled) ? 0.0 : 1.0;
    const qreal dimTarget = (m_state == State::Disabled) ? 0.45 : 1.0;
    const QColor ringTarget = targetRingColor();

    if (animated) {
        animate(m_morphAnim, morphTarget, 300);
        animate(m_dimAnim, dimTarget, 220);
        animate(m_ringColorAnim, ringTarget, 320);
    } else {
        m_morphAnim->stop();
        m_dimAnim->stop();
        m_ringColorAnim->stop();
        m_morph = morphTarget;
        m_dim = dimTarget;
        m_ringColor = ringTarget;
    }

    updateLoops();
    update();
}

void StartStopButton::animate(QPropertyAnimation *anim, const QVariant &to, int duration) {
    anim->stop();
    if (!MotionPrefs::enabled()) {
        setProperty(anim->propertyName().constData(), to);
        return;
    }
    anim->setDuration(duration);
    anim->setEasingCurve(QEasingCurve::InOutCubic);
    anim->setStartValue(property(anim->propertyName().constData()));
    anim->setEndValue(to);
    anim->start();
}

void StartStopButton::setLoopRunning(QPropertyAnimation *anim, bool running) {
    if (running) {
        if (anim->state() != QAbstractAnimation::Running) anim->start();
        return;
    }
    anim->stop();
    if (anim == m_spinAnim) m_spin = 0.0;
    update();
}


void StartStopButton::updateLoops() {
    const bool spinning = (m_state == State::Connecting || m_state == State::Disconnecting) && MotionPrefs::enabled();
    setLoopRunning(m_spinAnim, m_shown && spinning);
}

void StartStopButton::showEvent(QShowEvent *e) {
    QToolButton::showEvent(e);
    m_shown = true;
    updateLoops();
}

void StartStopButton::hideEvent(QHideEvent *e) {
    m_shown = false;
    setLoopRunning(m_spinAnim, false);
    QToolButton::hideEvent(e);
}

bool StartStopButton::event(QEvent *e) {
    // QWidget::event drops a disabled widget's context menu before consulting the policy, and the button is disabled when nothing can start.
    if (e->type() == QEvent::ContextMenu && !isEnabled() && contextMenuPolicy() == Qt::CustomContextMenu) {
        emit customContextMenuRequested(static_cast<QContextMenuEvent *>(e)->pos());
        return true;
    }
    // The failure kind behind a Fault can change while the lock stays Fault.
    if (e->type() == QEvent::ToolTip && m_lock == Lock::Fault) updateToolTip();
    return QToolButton::event(e);
}

void StartStopButton::changeEvent(QEvent *e) {
    switch (e->type()) {
        case QEvent::StyleChange:
        case QEvent::PaletteChange:
        case QEvent::ThemeChange:
            // The cached chrome was rendered through the old style/palette.
            m_chromeCache = QPixmap();
            if (m_ringColorAnim) m_ringColorAnim->stop();
            setRingColor(targetRingColor());
            break;
        case QEvent::LanguageChange:
            updateToolTip();
            break;
        default:
            break;
    }
    QToolButton::changeEvent(e);
}

QColor StartStopButton::modeColor(Mode m) const {
    if (palette().color(QPalette::Window).lightness() >= 128) {
        if (m == Mode::Core) return QColor("#147647");
        if (m == Mode::SystemProxy) return QColor("#ac224a");
        if (m == Mode::Tun) return QColor("#c31442");
    }
    switch (m) {
        case Mode::Core: return {0x22C55E};                  // green-500
        case Mode::SystemProxy: return {0xFB7185};           // rose-400
        case Mode::Tun: return {0xF43F5E};                   // rose-500 primary
        case Mode::Off:
        default: return idleRingColor();
    }
}

QColor StartStopButton::idleRingColor() const {
    QColor c = palette().color(QPalette::WindowText);
    c.setAlphaF(0.12);
    return c;
}

QColor StartStopButton::glyphColor() const {
    return palette().color(QPalette::ButtonText);
}

QColor StartStopButton::targetRingColor() const {
    switch (m_state) {
        case State::Connecting:
        case State::Disconnecting: return palette().color(QPalette::Window).lightness() < 128
                ? QColor("#ffb32c") : QColor("#a14c08");
        case State::Running: return modeColor(m_mode);
        default: return idleRingColor();
    }
}

void StartStopButton::ensureChromeCache() {
    if (size().isEmpty()) {
        m_chromeCache = QPixmap();
        return;
    }

    QStyleOptionToolButton opt;
    initStyleOption(&opt);
    opt.text.clear();
    opt.icon = QIcon();
    opt.iconSize = QSize();
    opt.features &= ~QStyleOptionToolButton::HasMenu;
    opt.subControls &= ~QStyle::SC_ToolButtonMenu;
    opt.arrowType = Qt::NoArrow;
    if (m_state == State::Disconnecting) {
        // Force the frame to look enabled: a stop is not clickable but must not look dead.
        opt.state |= QStyle::State_Enabled;
        opt.state &= ~QStyle::State_Sunken;
    }

    const qreal dpr = devicePixelRatioF();
    const uint stateKey = static_cast<uint>(opt.state);
    const uint subKey = static_cast<uint>(opt.activeSubControls);
    if (!m_chromeCache.isNull() && m_chromeKeySize == size() && qFuzzyCompare(m_chromeKeyDpr, dpr) &&
        m_chromeKeyState == stateKey && m_chromeKeySub == subKey) {
        return;
    }

    QPixmap pm(size() * dpr);
    pm.setDevicePixelRatio(dpr);
    pm.fill(Qt::transparent);
    QPainter pp(&pm);
    pp.setRenderHint(QPainter::Antialiasing, true);
    style()->drawComplexControl(QStyle::CC_ToolButton, &opt, &pp, this);
    pp.end();

    m_chromeCache = pm;
    m_chromeKeySize = size();
    m_chromeKeyDpr = dpr;
    m_chromeKeyState = stateKey;
    m_chromeKeySub = subKey;
}

void StartStopButton::paintEvent(QPaintEvent *) {
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing, true);

    ensureChromeCache();
    p.drawPixmap(0, 0, m_chromeCache);

    const QRectF cr = contentsRect();
    const qreal D = qMin(cr.width(), cr.height());
    const QPointF c = cr.center();

    const qreal scale = 1.0 - 0.06 * m_press;
    p.translate(c);
    p.scale(scale, scale);
    p.translate(-c);

    const qreal penW = qMax(1.1, D * 0.045);
    const qreal R = D * 0.34;
    const QRectF rr(c.x() - R, c.y() - R, 2 * R, 2 * R);

    p.setOpacity(m_dim);

    // Without the spin loop, the working states draw the plain ring of the last branch.
    if ((m_state == State::Connecting || m_state == State::Disconnecting) && m_spinAnim->state() == QAbstractAnimation::Running) {
        p.setBrush(Qt::NoBrush);
        QColor track = m_ringColor;
        track.setAlphaF(0.16);
        QPen trackPen(track, penW);
        p.setPen(trackPen);
        p.drawEllipse(c, R, R);

        QPen arcPen(m_ringColor, penW);
        arcPen.setCapStyle(Qt::RoundCap);
        p.setPen(arcPen);
        const int startAngle = static_cast<int>(-m_spin * 16); // Qt: 1/16 deg
        const int spanAngle = -96 * 16;                        // sweep clockwise
        p.drawArc(rr, startAngle, spanAngle);
    } else if (m_state == State::Running) {
        constexpr qreal kSteadyGlow = 0.18;

        const qreal glowR = R + penW * 1.35;
        const qreal ringStop = R / glowR;
        QColor gPeak = m_ringColor;
        gPeak.setAlphaF(0.10 + 0.22 * kSteadyGlow);
        QColor gEdge = m_ringColor;
        gEdge.setAlphaF(0.0);
        // Transparent up to the ring stop, so the halo spreads outward only.
        QRadialGradient g(c, glowR);
        g.setColorAt(0.0, gEdge);
        g.setColorAt(ringStop * 0.9, gEdge);
        g.setColorAt(ringStop, gPeak);
        g.setColorAt(1.0, gEdge);
        p.setPen(Qt::NoPen);
        p.setBrush(g);
        p.drawEllipse(c, glowR, glowR);

        p.setBrush(Qt::NoBrush);
        QColor base = m_ringColor.lighter(static_cast<int>(102 + 4 * kSteadyGlow));
        base.setAlphaF(0.95);
        QConicalGradient cg(c, 90.0);
        cg.setColorAt(0.0, base.lighter(108));
        cg.setColorAt(0.5, base);
        cg.setColorAt(1.0, base.lighter(108));
        QPen ringPen(QBrush(cg), penW);
        ringPen.setCapStyle(Qt::RoundCap);
        p.setPen(ringPen);
        p.drawEllipse(c, R, R);
    } else {
        p.setBrush(Qt::NoBrush);
        QPen ringPen(m_ringColor, penW);
        ringPen.setCapStyle(Qt::RoundCap);
        p.setPen(ringPen);
        p.drawEllipse(c, R, R);
    }

    const int glyphSide = qRound(D * .42);
    const QRect glyphRect(QPoint(qRound(c.x() - glyphSide / 2.0), qRound(c.y() - glyphSide / 2.0)),
                          QSize(glyphSide, glyphSide));
    const qreal glyphOpacity = m_dim * (m_state == State::Disconnecting ? .5 : 1.0);
    const auto paintGlyph = [&](const QString &name, qreal weight) {
        if (weight <= 0.) return;
        p.setOpacity(glyphOpacity * weight);
        ThemedIcon(name, glyphColor()).paint(&p, glyphRect);
    };
    paintGlyph(QStringLiteral("play"), 1.0 - m_morph);
    paintGlyph(QStringLiteral("stop"), m_morph);

    if (m_lock != Lock::Hidden) {
        // Outside the press scale and m_dim: the lock must stay legible on a disabled button.
        p.resetTransform();
        paintLock(p, cr);
    }
}

QRectF StartStopButton::lockBox(const QRectF &area) const {
    const qreal D = qMin(area.width(), area.height());
    const qreal L = D * 0.31;
    const qreal margin = D * 0.01;
    return {area.right() - margin - L, area.bottom() - margin - L, L, L};
}

QColor StartStopButton::lockColor() const {
    const bool dark = palette().color(QPalette::Window).lightness() < 128;
    switch (m_lock) {
        case Lock::Pending: {
            QColor neutral = palette().color(QPalette::WindowText);
            neutral.setAlpha(255);
            return neutral;
        }
        case Lock::Blocking: return dark ? QColor(0xF5, 0x9E, 0x0B) : QColor(0xB4, 0x53, 0x09);
        case Lock::Fault: return dark ? QColor(0xEF, 0x44, 0x44) : QColor(0xB9, 0x1C, 0x1C);
        default: return dark ? QColor(0x22, 0xC5, 0x5E) : QColor(0x15, 0x80, 0x3D);
    }
}

qreal StartStopButton::lockOpacity() const {
    switch (m_lock) {
        case Lock::Pending: return 0.55;
        case Lock::Passing: return 0.75;
        default: return 1.0;
    }
}

void StartStopButton::paintLock(QPainter &p, const QRectF &area) {
    const QRectF box = lockBox(area);
    const qreal diameter = box.width();
    const auto window = palette().color(QPalette::Window);
    const auto fill = lockColor();
    const bool warning = m_lock == Lock::Blocking || m_lock == Lock::Fault;

    p.setOpacity(lockOpacity());
    p.setBrush(window);
    p.setPen(QPen(fill, 1));
    p.drawEllipse(box);
    const int inset = qRound(diameter * .12);
    ThemedIcon(warning ? QStringLiteral("alert") : QStringLiteral("lock"), fill)
        .paint(&p, box.toAlignedRect().adjusted(inset, inset, -inset, -inset));
}
