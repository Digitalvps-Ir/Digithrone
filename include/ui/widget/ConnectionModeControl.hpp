#pragma once

#include <QCheckBox>
#include <QVariantAnimation>

class ConnectionModeControl final : public QCheckBox {
public:
    explicit ConnectionModeControl(QWidget *parent = nullptr);

    [[nodiscard]] QSize sizeHint() const override;
    [[nodiscard]] QSize minimumSizeHint() const override;

protected:
    bool hitButton(const QPoint &position) const override;
    void paintEvent(QPaintEvent *event) override;
    void hideEvent(QHideEvent *event) override;

private:
    QVariantAnimation slide;
    qreal position = 0;
};
