//! Shared paint and hit-test geometry, in device-independent units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub w: i32,
    pub h: i32,
    pub top: i32,
    pub first: i32,
    pub row: i32,
    pub split: i32,
    pub page: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    None,
    Page(usize),
    Theme,
    Group,
    Search,
    Test,
    Row(usize),
    Probe(usize),
    Primary,
    Import,
    Edit,
    Section(usize),
    Tun,
    Local,
    System,
    Refresh,
    Restore,
    Sort(usize),
    Archive,
    Uplink,
    CheckUdp,
    AddFeed,
    UpdateFeed,
    ScheduleFeed,
    ResetFeed,
    RemoveSplit,
    RestoreSplit,
    ModeSplit,
}
impl Layout {
    pub fn new(w: i32, h: i32, page: usize) -> Self {
        let top = if page != 0 {
            66
        } else if h >= 730 {
            330
        } else if h >= 585 {
            270
        } else {
            222
        };
        Self {
            w,
            h,
            page,
            top,
            first: top + 82,
            row: if h < 730 { 34 } else { 40 },
            split: w - (w * 37 / 100).clamp(312, 510),
        }
    }
    pub fn search_y(self) -> i32 {
        self.top + if self.page == 2 { 48 } else { 13 }
    }
    pub fn search(self) -> (i32, i32) {
        if self.page == 2 {
            return (34, (self.w - 430).clamp(196, 360));
        }
        let space = self.w - 642;
        let width = space.min(350);
        (332 + (space - width) / 2, width)
    }
    pub fn schedule_width(self) -> i32 {
        (self.w - 706).clamp(54, 175)
    }
    pub fn route_locked(page: usize, in_use: bool) -> bool {
        page == 1 && in_use
    }
    pub fn visible(self) -> usize {
        ((self.h - 44 - self.first) / self.row).max(1) as usize
    }
    pub fn metric(self, i: usize) -> i32 {
        (self.w - 94) * [47, 30, 13][i] / 100 + 54
    }
    pub fn tool_x(self) -> (i32, i32, i32) {
        if self.w >= 964 {
            (450, 112, 572)
        } else {
            (397, 80, 484)
        }
    }
    pub fn hit(self, x: i32, y: i32) -> Hit {
        use Hit::*;
        if (7..50).contains(&y) {
            let (udp, size, feeds) = self.tool_x();
            if (12..44).contains(&y) {
                if self.page == 0 && (udp..udp + size).contains(&x) {
                    return CheckUdp;
                }
                if (feeds..feeds + 82).contains(&x) {
                    return Page(4);
                }
            }
            return match x {
                16..=59 => Theme,
                60..=103 => Page(2),
                104..=147 => Page(1),
                148..=191 => Page(0),
                192..=235 => Refresh,
                236..=279 => Archive,
                280..=444 if x < udp - 3 => Uplink,
                _ => None,
            };
        }
        if self.page == 0 && x >= self.split + 20 && x < self.w - 36 {
            if (self.top - 62..self.top - 22).contains(&y) {
                return Primary;
            }
            if (self.top - 102..self.top - 66).contains(&y) {
                return match (x - self.split - 20) * 3 / (self.w - self.split - 56) {
                    0 => Tun,
                    1 => System,
                    _ => Local,
                };
            }
        }
        if (self.top + 6..self.top + 47).contains(&y) {
            if self.page == 1 && (228..390).contains(&x) {
                return Page(3);
            }
            if self.page == 4 {
                return match x {
                    34..=157 => AddFeed,
                    166..=297 => UpdateFeed,
                    306..=427 => ResetFeed,
                    436..=524 => Page(0),
                    533..=708 if x < 533 + self.schedule_width() => ScheduleFeed,
                    _ => None,
                };
            }
            if self.page == 2 {
                return match x {
                    34..=557 if (x - 34) % 106 < 100 => Section(4 - ((x - 34) / 106) as usize),
                    _ => None,
                };
            }
            if self.page == 3 {
                match x {
                    34..=164 => return Primary,
                    174..=277 => return RemoveSplit,
                    287..=397 => return ModeSplit,
                    407..=512 => return RestoreSplit,
                    522..=605 => return Page(1),
                    _ => return None,
                }
            }
            if self.page != 0 {
                return if (32..220).contains(&x) {
                    Primary
                } else {
                    None
                };
            }
            return match x {
                32..=145 => Test,
                146..=238 => Import,
                246..=321 => Edit,
                _ if x > self.w - 303 && x < self.w - 140 => Group,
                _ if {
                    let (start, width) = self.search();
                    (start..start + width).contains(&x)
                } =>
                {
                    Search
                }
                _ => None,
            };
        }
        if self.page == 0 && (self.top + 48..self.first).contains(&y) {
            for i in 0..3 {
                if (self.metric(i) - 78..self.metric(i) + 12).contains(&x) {
                    return Sort(i);
                }
            }
        }
        if (self.first..self.first + self.visible() as i32 * self.row).contains(&y)
            && (32..self.w - 32).contains(&x)
        {
            let n = ((y - self.first) / self.row) as usize;
            return if x < 80 && self.page == 0 {
                Probe(n)
            } else {
                Row(n)
            };
        }
        if y >= self.h - 36 && x < 172 {
            return Restore;
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_collisions() {
        for w in [760, 840, 1024, 1280, 1920] {
            for h in [460, 520, 600, 720, 820, 1080] {
                for page in 0..5 {
                    let l = Layout::new(w, h, page);
                    assert!(l.first + l.visible() as i32 * l.row <= h - 40);
                    let (udp, size, feed) = l.tool_x();
                    assert!(udp + size < feed && feed + 82 <= w - 192);
                    assert_eq!(l.hit(feed + 3, 18), Hit::Page(4));
                    if page == 0 {
                        assert_eq!(l.hit(udp + 10, 25), Hit::CheckUdp)
                    }
                    assert_eq!(Layout::route_locked(page, true), page == 1);
                    assert!(!Layout::route_locked(page, false));
                    if page == 2 {
                        for i in 0..5 {
                            assert_eq!(
                                l.hit(84 + 106 * i, l.top + 26),
                                Hit::Section(4 - i as usize)
                            );
                        }
                    }
                    if page == 0 {
                        assert_eq!(l.hit(284, l.top + 26), Hit::Edit);
                        assert!(l.search().0 >= 332 && l.search().0 + l.search().1 <= w - 310);
                    }
                    if page == 4 {
                        assert!(533 + l.schedule_width() <= w - 170);
                        assert_eq!(l.hit(w - 136, l.top + 26), Hit::None);
                        for (x, expected) in [
                            (52, Hit::AddFeed),
                            (213, Hit::UpdateFeed),
                            (324, Hit::ResetFeed),
                            (455, Hit::Page(0)),
                            (545, Hit::ScheduleFeed),
                        ] {
                            assert_eq!(l.hit(x, l.top + 24), expected)
                        }
                    }
                    if page == 3 {
                        for (x, hit) in [
                            (56, Hit::Primary),
                            (198, Hit::RemoveSplit),
                            (338, Hit::ModeSplit),
                            (444, Hit::RestoreSplit),
                            (575, Hit::Page(1)),
                        ] {
                            assert_eq!(l.hit(x, l.top + 24), hit);
                        }
                    }
                    for i in 0..l.visible() {
                        assert_eq!(l.hit(w - 64, l.first + (i as i32) * l.row + 7), Hit::Row(i))
                    }
                    if page == 0 {
                        assert_eq!(l.hit(l.search().0 + 8, l.top + 18), Hit::Search);
                        assert_eq!(l.hit(w - 105, l.top - 38), Hit::Primary);
                        assert_eq!(l.hit(w - 105, l.top - 80), Hit::Local);
                        assert_eq!(l.hit(l.split + 30, l.top - 80), Hit::Tun);
                        for i in 0..3 {
                            assert_eq!(l.hit(l.metric(i) - 5, l.top + 65), Hit::Sort(i))
                        }
                    }
                }
            }
        }
    }
}
