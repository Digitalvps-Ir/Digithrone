#pragma once

#include <QCheckBox>

class ConnectionModeControl final : public QCheckBox {
public:
    explicit ConnectionModeControl(QWidget *parent = nullptr);

    [[nodiscard]] QSize sizeHint() const override;
    [[nodiscard]] QSize minimumSizeHint() const override;

protected:
    bool hitButton(const QPoint &position) const override;
    void paintEvent(QPaintEvent *event) override;
};
