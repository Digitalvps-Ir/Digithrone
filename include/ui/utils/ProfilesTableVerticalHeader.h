#pragma once

#include <QHeaderView>

class ProfilesTableModel;
class ProfilesFilterProxyModel;
class ProfilesTableMotion;

class ProfilesTableVerticalHeader : public QHeaderView {
    Q_OBJECT
public:
    explicit ProfilesTableVerticalHeader(QWidget *parent = nullptr);

    // Sections are numbered in `proxy`'s row space (may be null); labels come from `model`.
    void setProfilesModel(ProfilesTableModel *model, ProfilesFilterProxyModel *proxy = nullptr);
    ProfilesTableModel *profilesModel() const { return m_model; }

    void updateWidthFromRowCount();
    bool setPinnedVisible(bool visible);
    void setMotion(const ProfilesTableMotion *motion) { m_motion = motion; }

protected:
    void paintSection(QPainter *painter, const QRect &rect, int logicalIndex) const override;
    void mouseMoveEvent(QMouseEvent *event) override;
    void leaveEvent(QEvent *event) override;

private:
    void paintMovingSection(QPainter *painter, const QRect &rect, int logicalIndex) const;
    void setHoveredSection(int section);

    const ProfilesTableMotion *m_motion = nullptr;
    ProfilesTableModel *m_model = nullptr;
    ProfilesFilterProxyModel *m_proxy = nullptr;
    bool m_pinnedVisible = false;
    int m_hoveredSection = -1;
};
