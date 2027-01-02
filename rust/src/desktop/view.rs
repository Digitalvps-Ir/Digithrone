//! Native, RTL Pulse rendering. Coordinates are shared with layout hit testing.
use super::*;
use digithrone::pulse::{self, clean_name};
pub(super) fn rgb(v: u32) -> u32 {
    v.swap_bytes() >> 8
}
pub(super) struct Colors {
    pub(super) bg: u32,
    pub(super) panel: u32,
    pub(super) fg: u32,
    pub(super) muted: u32,
    pub(super) line: u32,
    pub(super) accent: u32,
    pub(super) blue: u32,
    pub(super) base: u32,
    pub(super) selected: u32,
    pub(super) ok: u32,
}
impl Colors {
    pub(super) fn new(light: bool) -> Self {
        if light {
            Self {
                bg: 0xf4f6fa,
                panel: 0xffffff,
                fg: 0x172234,
                muted: 0x53647a,
                line: 0xd7dfe9,
                accent: 0xcf1846,
                blue: 0x5345cb,
                base: 0xf1f4f8,
                selected: 0xffedf2,
                ok: 0x00785d,
            }
        } else {
            Self {
                bg: 0x090e14,
                panel: 0x10171f,
                fg: 0xf2f6fa,
                muted: 0xa1b2c7,
                line: 0x253343,
                accent: 0xff5575,
                blue: 0xa7adff,
                base: 0x192431,
                selected: 0x2b1e2a,
                ok: 0x35e0b2,
            }
        }
    }
}
fn protocol(p: &str) -> &str {
    match p {
        "wireguard" => "WireGuard",
        "xrayvless" => "VLESS",
        "vmess" => "VMess",
        "socks" => "SOCKS5",
        "http" => "HTTP",
        "https" => "HTTPS",
        "trojan" => "Trojan",
        "chain" => "Chain",
        "hysteria2" => "Hysteria2",
        "shadowsocks" => "Shadowsocks",
        x => x,
    }
}
fn quality(score: Option<&Result<Quality>>, i: usize, pending: bool) -> String {
    match score {
        Some(Ok(q)) => match [q.ping, q.jitter, q.loss][i] {
            Some(v) if i == 2 => format!("{v:.0}%"),
            Some(v) => format!("{v:.1} ms"),
            None => "—".into(),
        },
        Some(Err(_)) => "N/A".into(),
        _ if pending => "…".into(),
        _ => "—".into(),
    }
}
impl Canvas {
    #[allow(clippy::too_many_arguments)]
    fn round(&self, x: i32, y: i32, w: i32, h: i32, r: i32, bg: u32, line: u32) {
        unsafe {
            let b = CreateSolidBrush(rgb(bg));
            let p = CreatePen(PS_SOLID, 1, rgb(line));
            let ob = SelectObject(self.dc, b);
            let op = SelectObject(self.dc, p);
            let t = self.rect(x, y, w, h);
            RoundRect(
                self.dc,
                t.left,
                t.top,
                t.right,
                t.bottom,
                self.px(2 * r),
                self.px(2 * r),
            );
            SelectObject(self.dc, op);
            SelectObject(self.dc, ob);
            DeleteObject(b);
            DeleteObject(p);
        }
    }
    fn text(&self, x: i32, y: i32, w: i32, txt: &str, ink: u32, style: usize) {
        if w <= 0 {
            return;
        }
        unsafe {
            let mut bounds = self.rect(x, y, w, 28);
            let fa = typography::persian(txt);
            let old = SelectObject(self.dc, self.fonts[style % 3 + if fa { 3 } else { 0 }]);
            SetTextColor(self.dc, rgb(ink));
            let align = match style / 3 {
                0 => DT_RIGHT,
                1 => DT_CENTER,
                _ => DT_LEFT,
            };
            let rtl = if fa { DT_RTLREADING } else { 0 };
            DrawTextW(
                self.dc,
                wide(txt).as_ptr(),
                -1,
                &mut bounds,
                align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX | rtl,
            );
            SelectObject(self.dc, old);
        }
    }
    fn bitmap(&self, rect: [i32; 4], wh: [i32; 2], pixels: *const std::ffi::c_void) {
        let [x, y, w, h] = rect;
        let [width, height] = wh;
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            SetStretchBltMode(self.dc, HALFTONE);
            SetBrushOrgEx(self.dc, 0, 0, null_mut());
            StretchDIBits(
                self.dc,
                self.px(x),
                self.px(y),
                self.px(w),
                self.px(h),
                0,
                0,
                width,
                height,
                pixels,
                &bi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
    fn icon(&self, i: usize, x: i32, y: i32, size: i32, bg: u32, ink: u32) {
        let mut pic = [0u32; 2304];
        for (v, b) in pic.iter_mut().zip(pulse::icon(i).as_chunks::<4>().0) {
            let front = if i == 0 || i == 9 {
                u32::from_le_bytes([b[0], b[1], b[2], 0])
            } else {
                ink
            };
            let alpha = b[3] as u32;
            let chan = |s: u32| {
                ((((front >> s) & 255) * alpha + ((bg >> s) & 255) * (255 - alpha)) / 255) << s
            };
            *v = chan(0) | chan(8) | chan(16);
        }
        self.bitmap([x, y, size, size], [48, 48], pic.as_ptr().cast())
    }
    fn flag(&self, code: &str, x: i32, y: i32, sz: i32) {
        if let Some(b) = pulse::flag(code) {
            self.bitmap([x, y, sz, sz * 3 / 4], [40, 30], b.as_ptr().cast())
        }
    }
    fn graph(&self, a: &App, x: i32, y: i32, w: i32, h: i32, c: &Colors) {
        let samples = &a.history.samples;
        let peak = samples.iter().flatten().copied().fold(0.001f64, f64::max);
        self.fill(x, y + h, w, 1, c.line);
        if samples.len() < 2 {
            return;
        }
        for k in 0..2 {
            let points: Vec<POINT> = samples
                .iter()
                .enumerate()
                .map(|(i, p)| POINT {
                    x: self.px(x + w - (samples.len() - 1 - i) as i32 * w / 59),
                    y: self.px(y + h - (h as f64 * p[k] / peak).round() as i32),
                })
                .collect();
            unsafe {
                let p = CreatePen(PS_SOLID, self.px(2), rgb([c.accent, c.blue][k]));
                let old = SelectObject(self.dc, p);
                Polyline(self.dc, points.as_ptr(), points.len() as i32);
                SelectObject(self.dc, old);
                DeleteObject(p);
            }
        }
    }
    pub(super) fn draw(&self, a: &mut App, l: Layout) {
        let c = Colors::new(a.light);
        let Layout {
            w,
            h,
            top,
            first,
            row,
            split,
            ..
        } = l;
        self.fill(0, 0, w + 1, h + 1, c.bg);
        self.fill(0, 0, w, 55, c.panel);
        self.fill(0, 54, w, 1, c.line);
        self.icon(0, w - 50, 11, 32, c.panel, c.fg);
        self.text(w - 192, 13, 134, "DigiThrone", c.fg, 2);
        let (ux, uw, fx) = l.tool_x();
        if w >= fx + 396 {
            self.text(w - 306, 14, 104, "Rust Preview", c.accent, 0);
        }
        self.round(
            fx,
            12,
            82,
            32,
            7,
            if a.page == 4 { c.base } else { c.bg },
            c.line,
        );
        self.text(
            fx,
            14,
            82,
            "اشتراک‌ها",
            if a.page == 4 { c.accent } else { c.fg },
            4,
        );
        if a.page == 0 {
            let score = a.rows.get(a.index).and_then(|id| a.udp_results.get(id));
            let tcp_only = a
                .rows
                .get(a.index)
                .and_then(|id| a.db.profiles.get(id))
                .is_some_and(|p| p.tcp_only());
            let available = !tcp_only && !a.busy() && a.active.is_none() && !a.rows.is_empty();
            let label = if a.udp.is_some() {
                "آزمون UDP…".to_string()
            } else if let Some(n) = score {
                format!("UDP  {n}/{}  · F4", udp_probe::COUNT)
            } else {
                "آزمون UDP  \u{200f}·  F4".to_string()
            };
            let label = if tcp_only {
                "فقط TCP".into()
            } else if uw < 100 {
                if a.udp.is_some() {
                    "… UDP".into()
                } else if let Some(n) = score {
                    format!("UDP {n}/{}", udp_probe::COUNT)
                } else {
                    "UDP  F4".into()
                }
            } else {
                label
            };
            self.round(ux, 12, uw, 32, 7, c.bg, c.line);
            self.text(
                ux,
                14,
                uw,
                &label,
                if !available {
                    c.muted
                } else if score == Some(&udp_probe::COUNT) {
                    c.ok
                } else {
                    c.accent
                },
                4,
            );
        }
        for (i, icon) in [if a.light { 2 } else { 1 }, 3, 4, 5, 6, 10]
            .into_iter()
            .enumerate()
        {
            let x = 16 + i as i32 * 44;
            let selected = i + (if a.page == 3 { 1 } else { a.page }) == 3;
            let hover = a.hover == l.hit(x + 20, 26);
            let bg = if selected || hover { c.base } else { c.panel };
            if selected || hover {
                self.round(x, 8, 40, 38, 8, bg, bg)
            }
            self.icon(
                icon,
                x + 10,
                17,
                20,
                bg,
                if selected || hover { c.accent } else { c.muted },
            )
        }
        self.round(286, 12, ux - 294, 32, 7, c.bg, c.line);
        self.icon(13, 297, 19, 17, c.bg, c.muted);
        self.text(
            318,
            14,
            ux - 332,
            a.profile_id()
                .and_then(|id| a.pins.get(&id))
                .map(|v| v.2.as_str())
                .unwrap_or("مسیر ویندوز"),
            c.fg,
            0,
        );
        if a.page == 0 {
            let preview = a.rows.get(a.index).copied();
            let id = a.active.as_ref().map(|p| p.0).or(preview);
            let p = id.and_then(|k| a.db.profiles.get(&k));
            let code = id.and_then(|k| a.codes.get(&k)).map_or("", String::as_str);
            let name = p.map_or_else(
                || "پروفایلی انتخاب نشده است".into(),
                |p| clean_name(&p.name),
            );
            self.round(18, 68, split - 32, top - 78, 13, c.panel, c.line);
            self.round(split, 68, w - split - 18, top - 78, 13, c.panel, c.line);
            let small = top < 260;
            let diameter = (top - 86).min((split - 40) * 52 / 100);
            let width = (split - 38 - diameter).max(120);
            let left = 22 + diameter;
            let size = self.px(diameter).clamp(80, 490);
            a.globe.focus(code, a.motion && a.system_motion);
            let buf = a.globe.render(size as usize, a.light);
            self.bitmap(
                [22, 68 + (top - 78 - diameter) / 2, diameter, diameter],
                [size, size],
                buf.as_ptr().cast(),
            );
            self.text(
                left,
                76,
                width - 21,
                if a.active.is_some() {
                    "کشور پروفایل فعال"
                } else {
                    "کشور پروفایل انتخابی"
                },
                c.muted,
                0,
            );
            self.flag(code, left + width - 45, 108, 24);
            self.text(left, 102, width - 54, pulse::label(code), c.fg, 2);
            if top >= 300 {
                self.text(left, 133, width - 22, &name, c.muted, 0)
            }
            let y = if top < 300 { 130 } else { top - 151 };
            for (i, t) in ["دانلود", "آپلود"].iter().enumerate() {
                let x = left + (1 - i as i32) * width / 2;
                let value = a
                    .history
                    .samples
                    .back()
                    .map(|v| format!("{:.2} Mbps", v[i]))
                    .unwrap_or_else(|| "—".into());
                self.text(x, y, width / 2 - 18, t, [c.accent, c.blue][i], 0);
                self.text(x, y + 22, width / 2 - 18, &value, c.fg, 1);
            }
            if !small {
                self.graph(a, left + 3, top - 85, width - 25, 34, &c)
            }
            let addr = a
                .active
                .as_ref()
                .map(|p| p.1.address.to_string())
                .unwrap_or_else(|| {
                    if a.port == 0 {
                        "پورت خودکار".into()
                    } else {
                        format!("پورت {}", a.port)
                    }
                });
            self.text(left, top - 44, width - 21, &addr, c.muted, 0);
            let rx = split + 20;
            let rw = w - split - 56;
            let running = a.active.is_some();
            let wg = a.active.as_ref().and_then(|(_, s)| s.wireguard.as_ref());
            let failed = wg.is_some_and(|v| v.failure().is_some());
            let waiting = wg.is_some_and(|v| v.read()[0] > 0 && v.read()[2] == 0);
            let status = if failed {
                "خطای وایرگارد"
            } else if waiting {
                "در انتظار پاسخ"
            } else if wg.is_some_and(|v| v.read()[3] > 0) {
                if a.capture.is_some() {
                    "TUN · WireGuard ✓"
                } else if a.lease.is_some() {
                    "System · WireGuard ✓"
                } else {
                    "Local · WireGuard ✓"
                }
            } else if wg.is_some() {
                "آمادهٔ بررسی ترافیک"
            } else if a.capture.is_some() {
                if a.active
                    .as_ref()
                    .and_then(|(id, _)| a.db.profiles.get(id))
                    .is_some_and(|p| p.tcp_only())
                {
                    "TUN · TCP"
                } else {
                    "TUN · TCP + UDP"
                }
            } else if a.lease.is_some() {
                "پروکسی سیستم فعال"
            } else if running {
                "پروکسی محلی فعال"
            } else {
                "اتصال غیرفعال"
            };
            self.text(
                rx + 76,
                76,
                rw - 76,
                status,
                if failed {
                    c.accent
                } else if waiting {
                    c.muted
                } else if running {
                    c.ok
                } else {
                    c.fg
                },
                if small { 1 } else { 2 },
            );
            let n = if running {
                a.history.start.elapsed().as_secs()
            } else {
                0
            };
            self.text(
                rx,
                76,
                78,
                &format!("{:02}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60),
                c.muted,
                7,
            );
            if !small {
                self.flag(code, rx + rw - 22, 115, 20);
                self.text(rx + 91, 107, rw - 121, &name, c.fg, 1);
                self.text(
                    rx,
                    107,
                    92,
                    p.map_or("", |p| protocol(&p.protocol)),
                    c.muted,
                    6,
                )
            }
            if top >= 300 {
                for (i, title) in ["پینگ", "جیتر", "افت بسته"].iter().enumerate() {
                    let x = rx + (2 - i as i32) * rw / 3;
                    let score = id.and_then(|id| a.scores.get(&id));
                    self.text(x, 148, rw / 3, title, c.muted, 3);
                    self.text(
                        x,
                        170,
                        rw / 3,
                        &quality(score, i, id.is_some_and(|k| a.pending.contains(&k))),
                        c.fg,
                        4,
                    );
                }
            }
            self.round(rx, top - 101, rw, 34, 8, c.bg, c.line);
            for (i, title) in ["TUN IPv4", "پروکسی سیستم", "محلی"].iter().enumerate()
            {
                let x = rx + i as i32 * rw / 3;
                let chosen = if running {
                    a.lease.is_some()
                } else {
                    a.want_system
                };
                let on = if a.want_tun {
                    i == 0
                } else if chosen {
                    i == 1
                } else {
                    i == 2
                };
                if on {
                    self.round(x + 3, top - 98, rw / 3 - 6, 28, 6, c.base, c.base)
                }
                self.text(
                    x,
                    top - 98,
                    rw / 3,
                    title,
                    if on { c.accent } else { c.muted },
                    4,
                )
            }
            let supported = id.is_some_and(|k| a.supported.contains(&k));
            let enabled = running || supported;
            let button = if running {
                "توقف اتصال"
            } else if p.is_none() {
                "انتخاب پروفایل"
            } else if !supported {
                "جزئیات ناسازگاری"
            } else if a.want_tun {
                "شروع آزمایشی TUN"
            } else if a.want_system {
                "فعال‌سازی پروکسی سیستم"
            } else {
                "شروع پروکسی محلی"
            };
            let color = if enabled { c.accent } else { c.base };
            self.round(rx, top - 61, rw, 38, 9, color, color);
            self.text(
                rx,
                top - 56,
                rw,
                button,
                if !enabled {
                    c.muted
                } else if a.light {
                    0xffffff
                } else {
                    0x210710
                },
                4,
            );
        }
        self.round(18, top, w - 36, h - top - 38, 12, c.panel, c.line);
        self.text(
            w - 168,
            top + 11,
            128,
            ["پروفایل‌ها", "مسیریابی", "تنظیمات", "برنامه‌ها", "اشتراک‌ها"][a.page],
            c.fg,
            2,
        );
        let button = |x: i32, width: i32, txt: &str| {
            self.round(x, top + 10, width, 32, 7, c.bg, c.line);
            self.text(x, top + 12, width, txt, c.fg, 4)
        };
        if a.page == 0 {
            button(
                34,
                106,
                if a.rx.is_some() {
                    "در حال آزمون"
                } else {
                    "آزمون همه"
                },
            );
            button(150, 86, "افزودن");
            button(246, 76, "ویرایش");
            let group = a
                .group
                .and_then(|k| a.db.groups.get(&k).map(String::as_str))
                .unwrap_or(if a.group.is_some() {
                    "محلی"
                } else {
                    "همهٔ گروه‌ها"
                });
            button(w - 300, 150, group);
            let (x, width) = l.search();
            self.round(
                x,
                top + 10,
                width,
                32,
                7,
                c.bg,
                if a.searching { c.accent } else { c.line },
            );
            let text = if a.query.is_empty() && !a.searching {
                "جست‌وجوی پروفایل   F".into()
            } else {
                format!("{}{}", a.query, if a.searching { "  │" } else { "" })
            };
            if !a.searching {
                self.text(x + 7, top + 12, width - 15, &text, c.muted, 0);
            }
            self.text(w - 191, top + 51, 147, "نام", c.muted, 0);
            self.text(l.metric(0) + 28, top + 51, 112, "پروتکل", c.muted, 0);
            if w >= 936 {
                self.text(l.metric(0) + 146, top + 51, 67, "UDP", c.muted, 4)
            }
            if w >= 1180 {
                self.text(l.metric(0) + 221, top + 51, 111, "گروه", c.muted, 0)
            }
            for (i, t) in ["پینگ", "جیتر", "افت بسته"].iter().enumerate() {
                let title = if a.sort == Some(i) {
                    format!("↑ {t}")
                } else {
                    t.to_string()
                };
                self.text(l.metric(i) - 83, top + 51, 83, &title, c.muted, 0);
            }
        } else if a.page == 4 {
            button(
                34,
                123,
                if a.enter_link {
                    "ثبت لینک"
                } else {
                    "افزودن لینک"
                },
            );
            if a.enter_link {
                button(166, 131, "لغو");
            } else {
                button(
                    166,
                    131,
                    if a.feed_work.is_some() {
                        "در حال دریافت…"
                    } else {
                        "به‌روزرسانی"
                    },
                );
                let selected = a.db.feed_urls.keys().nth(a.index);
                button(
                    306,
                    121,
                    if selected.is_some_and(|id| *id < 0) {
                        "حذف اشتراک"
                    } else {
                        "بازنشانی"
                    },
                );
                button(436, 88, "بازگشت");
                button(
                    533,
                    l.schedule_width(),
                    if l.schedule_width() < 138 {
                        if selected.is_some_and(|id| a.db.hourly.contains(id)) {
                            "ساعتی ✓"
                        } else {
                            "ساعتی"
                        }
                    } else if selected.is_some_and(|id| a.db.hourly.contains(id)) {
                        "هر ساعت  ·  روشن"
                    } else {
                        "هر ساعت  ·  خاموش"
                    },
                );
                self.text(
                    42,
                    top + 49,
                    w - 90,
                    "ابتدا یک‌بار به‌روزرسانی کنید. دریافت ساعتی فقط در حالت قطع انجام می‌شود",
                    c.muted,
                    0,
                );
            }
        } else if a.page == 3 {
            button(34, 130, "افزودن برنامه");
            button(174, 103, "حذف قانون");
            button(287, 110, "حالت فهرست");
            button(407, 105, "بازنشانی");
            button(522, 83, "بازگشت");
            self.text(
                42,
                top + 49,
                w - 90,
                "تونل و پروکسی محلی  ·  مسدودسازی مقصد اولویت دارد",
                c.muted,
                0,
            );
        } else if a.page == 2 {
            for (i, title) in ["ظاهر", "اتصال", "پشتیبان", "وضعیت", "جزئیات", "DNS"]
                .iter()
                .enumerate()
            {
                let x = 34 + (5 - i as i32) * 88;
                if i == a.section {
                    self.round(x, top + 10, 82, 32, 7, c.bg, c.accent);
                    self.text(x, top + 12, 82, title, c.accent, 4);
                } else {
                    button(x, 82, title);
                }
            }
            let hint = if let Some(buf) = &a.buffer {
                format!(
                    "{}      {buf}│     ثبت با Enter    لغو با Esc",
                    diagnostics::numeric_label(a.index)
                )
            } else {
                match a.section {
                    0 => "نمای برنامه و حرکت کرهٔ زمین".into(),
                    1 => "تنظیمات اتصال و تفکیک ترافیک برنامه‌ها".into(),
                    5 if a.searching => "ثبت با Enter    لغو با Esc    خالی برای پیش‌فرض".into(),
                    5 => match a.index {
                        0 => match a.dns.strategy {
                            digithrone::dns::Strategy::AsIs => {
                                "مسیریابی بر پایهٔ نام دامنه، بدون جست‌وجوی IP"
                            }
                            digithrone::dns::Strategy::IPIfNonMatch => {
                                "فقط در صورت نبود قانون منطبق، IP از DNS مستقیم پرسیده می‌شود"
                            }
                            digithrone::dns::Strategy::IPOnDemand => {
                                "هنگام رسیدن به قانون IP، نام دامنه به DNS مستقیم فرستاده می‌شود"
                            }
                        },
                        1 => "برای مسیر مستقیم و قوانین IP  ·  UDP، TCP، TLS یا HTTPS",
                        6 => "درخواست‌های انتخابی در مسیر پروکسی تونل پاسخ خالی می‌گیرند",
                        8 => "فقط DNS مستقیم سفارشی  ·  تا پنج دقیقه یا انقضای پاسخ  ·  پاک‌سازی با قطع اتصال",
                        9 => "نام مقصد از ابتدای ارتباط وب خوانده می‌شود و IP مقصد تغییر نمی‌کند",
                        10 => "فقط DNS پروکسی در تونل  ·  محدودهٔ 198.18.0.0/15 را برای نام‌های موقت رزرو می‌کند",
                        11 => "فقط نام‌های یکتا از پاسخ‌های معتبر DNS تونل، حداکثر دو دقیقه",
                        12 => "نام مقصد پروکسی پیش از اتصال با DNS مستقیم جست‌وجو می‌شود",
                        13 => "فایل JSON مخصوص DigiThrone را انتخاب و تغییرات را بازبینی کنید",
                        14 => "این فایل شامل نشانی‌های DNS و ورودی‌های Hosts است",
                        7 => "آزمون F4 از سرور DNS انتخابی و از مسیر پروفایل استفاده می‌کند",
                        2 => "برای پیدا کردن IP سرور اتصال، پیش از برقراری تونل",
                        4 => "نام و IP ثابت برای مسیر مستقیم  ·  چند نشانی را با ویرگول انگلیسی جدا کنید",
                        5 => "مهلت پاسخ برای مسیر مستقیم و بررسی قوانین IP به میلی‌ثانیه",
                        _ => "پورت ۵۳ در مسیر پروکسی  ·  TCP، TLS یا HTTPS",
                    }
                    .into(),
                    2 => "فقط داده‌های محلی Rust در همین حساب ویندوز ذخیره می‌شوند".into(),
                    3 => "نمای زندهٔ وضعیت  ·  F8     خط تیره یعنی هنوز داده‌ای ثبت نشده است".into(),
                    _ => format!(
                        "{} از {} تنظیم  ·  فقط خواندنی",
                        typography::count(a.setting_keys.len()),
                        typography::count(a.db.settings.len())
                    ),
                }
            };
            if a.section == 4 || (a.section == 5 && a.searching) {
                let (x, width) = l.search();
                let y = l.search_y();
                self.round(
                    x,
                    y - 2,
                    width,
                    31,
                    7,
                    c.bg,
                    if a.searching { c.accent } else { c.line },
                );
                if !a.searching {
                    let text = if a.setting_query.is_empty() {
                        "جست‌وجوی تنظیمات     F"
                    } else {
                        &a.setting_query
                    };
                    self.text(x + 10, y, width - 20, text, c.muted, 0);
                }
                self.text(
                    x + width + 12,
                    top + 48,
                    w - x - width - 56,
                    &hint,
                    c.muted,
                    0,
                );
            } else {
                self.text(42, top + 48, w - 90, &hint, c.muted, 0);
            }
        } else {
            button(228, 162, "تفکیک برنامه‌ها   F3");
            button(
                34,
                182,
                if a.in_use() {
                    "مسیر قفل است"
                } else {
                    "انتخاب مسیر"
                },
            );
            let message = format!(
                "تفکیک  ·  {}  ·  {} قانون",
                match a.db.settings.get("split_tunnel_mode").map(String::as_str) {
                    Some("include") => "فقط فهرست",
                    Some("exclude") => "به‌جز فهرست",
                    _ => "خاموش",
                },
                typography::count(
                    paths(&a.db)
                        .ok()
                        .and_then(|p| p["rules"].as_array().map(Vec::len))
                        .unwrap_or(0)
                )
            );
            self.text(400, top + 12, w - 592, &message, c.muted, 0);
            self.text(42, top + 48, w - 90, "مسیرهای ذخیره‌شده", c.muted, 0)
        }
        if a.count() == 0 {
            self.text(
                38,
                first + 5,
                w - 76,
                if a.page == 4 {
                    if a.enter_link {
                        "SOCKS5، HTTP، Trojan و سایر لینک‌ها  ·  ثبت با Enter"
                    } else {
                        "برای شروع، لینک کانفیگ یا اشتراک HTTPS را اضافه کنید"
                    }
                } else if a.page == 3 {
                    "برنامه‌ای انتخاب نشده است"
                } else if a.page == 2 {
                    if a.setting_query.is_empty() {
                        "تنظیمی از نسخهٔ قبلی وارد نشده است"
                    } else {
                        "تنظیمی با این نام پیدا نشد"
                    }
                } else if a.query.is_empty() {
                    "برای شروع یک پروفایل وارد کنید"
                } else {
                    "پروفایلی پیدا نشد"
                },
                c.muted,
                3,
            )
        }
        for (j, i) in (a.offset..a.count()).take(l.visible()).enumerate() {
            let y = first + j as i32 * row;
            let bg = if i == a.index {
                c.selected
            } else if a.hover == Hit::Row(j) || a.hover == Hit::Probe(j) {
                c.base
            } else {
                c.panel
            };
            if bg != c.panel {
                self.round(31, y, w - 62, row - 2, 7, bg, bg)
            } else {
                self.fill(40, y + row - 1, w - 80, 1, c.line)
            }
            if i == a.index {
                self.fill(w - 35, y + 3, 3, row - 8, c.accent)
            }
            let ty = y + (row - 28) / 2 - 1;
            if a.page == 0 {
                let id = a.rows[i];
                let p = &a.db.profiles[&id];
                let code = &a.codes[&id];
                if code.is_empty() {
                    self.icon(
                        if p.protocol == "wireguard" { 9 } else { 5 },
                        w - 67,
                        ty + 4,
                        19,
                        bg,
                        c.muted,
                    )
                } else {
                    self.flag(code, w - 68, ty + 6, 21)
                }
                let start = l.metric(0)
                    + if w >= 1180 {
                        343
                    } else if w >= 936 {
                        221
                    } else {
                        151
                    };
                if w >= 936 {
                    let n = a.udp_results.get(&id);
                    let label = if a.udp_row == Some(id) {
                        "…".into()
                    } else {
                        n.map_or_else(|| "—".into(), |n| format!("{n}/{}", udp_probe::COUNT))
                    };
                    self.text(
                        l.metric(0) + 146,
                        ty,
                        67,
                        &label,
                        match n {
                            Some(v) if *v == udp_probe::COUNT => c.ok,
                            Some(_) => c.accent,
                            None => c.muted,
                        },
                        4,
                    )
                }
                self.text(
                    start,
                    ty,
                    w - 78 - start,
                    &clean_name(&p.name),
                    if a.active.as_ref().is_some_and(|v| v.0 == id) {
                        c.ok
                    } else {
                        c.fg
                    },
                    1,
                );
                if w >= 1180 {
                    self.text(
                        l.metric(0) + 221,
                        ty,
                        111,
                        a.db.groups.get(&p.group).map_or("محلی", String::as_str),
                        c.muted,
                        0,
                    )
                }
                self.text(l.metric(0) + 28, ty, 112, protocol(&p.protocol), c.muted, 0);
                for k in 0..3 {
                    let label = quality(a.scores.get(&id), k, a.pending.contains(&id));
                    self.text(
                        l.metric(k) - 83,
                        ty,
                        83,
                        &label,
                        if k == 2
                            && a.scores.get(&id).is_some_and(|q| {
                                q.as_ref().is_ok_and(|q| q.loss.is_some_and(|v| v > 0.))
                            })
                        {
                            c.accent
                        } else {
                            c.fg
                        },
                        1,
                    )
                }
                self.icon(
                    6,
                    47,
                    ty + 5,
                    17,
                    bg,
                    if a.pending.contains(&id) {
                        c.accent
                    } else {
                        c.muted
                    },
                )
            } else if a.page == 1 {
                if let Some((id, r)) = a.db.routes.iter().nth(i) {
                    self.text(240, ty, w - 290, &r.name, c.fg, 1);
                    self.text(
                        46,
                        ty,
                        185,
                        &format!(
                            "{} قانون{}",
                            typography::count(r.rule_count),
                            if r.raw.is_none() && r.structured.is_none() {
                                "  ·  ناسازگار"
                            } else if a.db.settings.get("current_route_id") == Some(&id.to_string())
                            {
                                "  ·  انتخاب‌شده"
                            } else {
                                ""
                            }
                        ),
                        if r.raw.is_none() && r.structured.is_none() {
                            c.muted
                        } else {
                            c.ok
                        },
                        6,
                    )
                }
            } else if a.page == 4 {
                if let Some(&id) = a.db.feed_urls.keys().nth(i) {
                    let count = a.db.profiles.values().filter(|p| p.group == id).count();
                    let name =
                        a.db.groups
                            .get(&id)
                            .map(String::as_str)
                            .filter(|s| !s.contains("://") && !s.contains('?'))
                            .unwrap_or("اشتراک");
                    self.text(390, ty, w - 439, name, c.fg, 1);
                    self.text(
                        227,
                        ty,
                        138,
                        &format!("{} پروفایل", typography::count(count)),
                        c.muted,
                        4,
                    );
                    let age = a.db.feed_revisions.get(&id).map(|(_, stamp)| {
                        let now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs();
                        match now.saturating_sub(*stamp) / 60 {
                            0 => "همین حالا".to_string(),
                            n @ 1..60 => format!("{} دقیقه پیش", typography::count(n)),
                            n @ 60..1440 => format!("{} ساعت پیش", typography::count(n / 60)),
                            n => format!("{} روز پیش", typography::count(n / 1440)),
                        }
                    });
                    self.text(
                        44,
                        ty,
                        166,
                        age.as_deref().unwrap_or("نسخهٔ پایه"),
                        if age.is_some() { c.ok } else { c.muted },
                        6,
                    );
                }
            } else if a.page == 3 {
                if let Some((exe, action)) = a.app_rules.get(i) {
                    self.text(46, ty, 204, action, c.accent, 7);
                    self.text(270, ty, w - 318, exe, c.fg, 0);
                }
            } else if a.section == 5 {
                let title = [
                    "راهبرد دامنه  ·  Domain Strategy",
                    "DNS مستقیم",
                    "DNS سرور اتصال  ·  Bootstrap",
                    "DNS داخل تونل",
                    "نام‌های ثابت  ·  Hosts",
                    "مهلت DNS مستقیم  ·  ms",
                    "فیلتر درخواست‌های DNS تونل",
                    "سرور آزمون UDP  ·  F4",
                    "ظرفیت کش DNS مستقیم",
                    "تشخیص دامنه در تونل",
                    "نشانی مجازی  ·  FakeIP",
                    "نگاشت معکوس DNS تونل",
                    "تبدیل نام به IPv4 برای پروکسی",
                    "ورود تنظیمات DNS",
                    "خروجی تنظیمات DNS",
                ][i];
                let v = a.dns.value(i);
                let display = if i == 13 {
                    "انتخاب فایل JSON"
                } else if i == 14 {
                    "ذخیرهٔ فایل JSON"
                } else if v == "On" {
                    "روشن"
                } else if v == "Off" || (i == 8 && v.is_empty()) {
                    "خاموش"
                } else if v.is_empty() {
                    if i == 7 {
                        "1.1.1.1:53"
                    } else if i == 3 {
                        "مقصد اصلی"
                    } else if i == 4 {
                        "بدون ورودی"
                    } else if i == 5 {
                        "5000"
                    } else {
                        "ویندوز"
                    }
                } else {
                    v.as_str()
                };
                self.icon(if i == 0 { 13 } else { 6 }, w - 70, ty + 4, 20, bg, c.muted);
                self.text(w - 388, ty, 304, title, c.fg, 1);
                self.text(
                    48,
                    ty,
                    w - 460,
                    display,
                    if v.is_empty() { c.muted } else { c.accent },
                    7,
                );
            } else if a.section == 3 {
                let (title, value) = a.diagnostic(i);
                let col = w * 48 / 100;
                self.text(col + 22, ty, w - col - 76, title, c.fg, 1);
                self.text(
                    48,
                    ty,
                    col - 44,
                    &value,
                    if i == 1 && a.active.is_some() {
                        c.ok
                    } else {
                        c.fg
                    },
                    7,
                );
            } else if a.section == 2 {
                let (title, action) = match i {
                    0 => ("ایجاد پشتیبان رمزگذاری‌شده", "ذخیره"),
                    1 => ("بازیابی آخرین پشتیبان", "بازیابی"),
                    _ => ("بازگشت به وضعیت پیش از بازیابی", "بازگردانی"),
                };
                self.text(218, ty, w - 278, title, c.fg, 1);
                self.text(48, ty, 142, action, c.accent, 7);
            } else if a.section < 2 {
                let key = if a.section == 0 {
                    i + 1
                } else {
                    [0, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14][i]
                };
                let (icon, title, value) = match key {
                    0 => (
                        5,
                        "پورت محلی HTTP و SOCKS5",
                        if a.port == 0 {
                            "خودکار".to_string()
                        } else {
                            a.port.to_string()
                        },
                    ),
                    1 => (
                        if a.light { 1 } else { 2 },
                        "پوسته",
                        if a.light { "روشن" } else { "تیره" }.into(),
                    ),
                    2 => (
                        13,
                        "حرکت کرهٔ زمین",
                        if !a.system_motion {
                            "غیرفعال در ویندوز"
                        } else if a.motion {
                            "روشن"
                        } else {
                            "خاموش"
                        }
                        .into(),
                    ),
                    3 => (
                        3,
                        "فاصلهٔ ردیف‌ها",
                        if a.compact {
                            "فشرده"
                        } else {
                            "معمولی"
                        }
                        .into(),
                    ),
                    4 => (
                        7,
                        "تعداد نمونه‌ها در آزمون پینگ (ICMP)",
                        format!("{} نمونه", typography::count(a.probes)),
                    ),
                    6 => (13, "اندازهٔ بستهٔ تونل (MTU)", format!("{} B", a.tuning.mtu)),
                    7 => (
                        7,
                        "آزمون‌های پینگ هم‌زمان",
                        typography::count(a.tuning.workers),
                    ),
                    8 => (7, "مهلت هر پینگ", format!("{} ms", a.tuning.timeout_ms)),
                    9 => (
                        10,
                        "خروجی PAC برای مرورگر",
                        if a.port == 0 {
                            "نیاز به پورت ثابت".into()
                        } else {
                            format!("127.0.0.1:{}", a.port)
                        },
                    ),
                    10 => (
                        7,
                        "ثبت مجموع مصرف روزانه · ۳۰ روز",
                        if a.history_error {
                            "خطای ثبت"
                        } else if a.usage.enabled {
                            "روشن"
                        } else {
                            "خاموش"
                        }
                        .into(),
                    ),
                    11 => (
                        7,
                        "مصرف روزانهٔ پروکسی",
                        format!("{} روز", typography::count(a.usage.daily.len())),
                    ),
                    12 => (10, "پاک کردن سابقهٔ مصرف", "با تأیید".into()),
                    13 => (10, "افزودن VPN شخصی ویندوز", "پروفایل جدید".into()),
                    14 => (
                        10,
                        "Windows VPN · IKEv2 / L2TP / PPTP",
                        if a.native.is_some() {
                            "قطع اتصال"
                        } else {
                            "انتخاب و اتصال"
                        }
                        .into(),
                    ),
                    _ => (
                        10,
                        "تفکیک برنامه‌ها",
                        format!("{} قانون", typography::count(a.app_rules.len())),
                    ),
                };
                self.icon(icon, w - 70, ty + 4, 20, bg, c.muted);
                self.text(263, ty, w - 347, title, c.fg, 1);
                self.text(48, ty, 198, &value, c.accent, 7);
            } else if let Some((k, v)) = a
                .setting_keys
                .get(i)
                .and_then(|key| a.db.settings.get_key_value(key))
            {
                let public = matches!(
                    k.as_str(),
                    "vpn_mtu"
                        | "test_concurrent"
                        | "inbound_socks_port"
                        | "dns_cache_capacity"
                        | "current_route_id"
                        | "split_tunnel_mode"
                        | "tun_engine"
                        | "url_test_timeout_ms"
                ) || matches!(v.as_str(), "true" | "false");
                let label = diagnostics::setting_label(k);
                if label == k {
                    self.text(264, ty, w - 312, k, c.fg, 0);
                } else {
                    self.text(w - 292, ty, 240, label, c.fg, 1);
                    self.text(244, ty, w - 554, k, c.muted, 6);
                }
                self.text(
                    48,
                    ty,
                    198,
                    if public {
                        match v.as_str() {
                            "true" => "روشن",
                            "false" => "خاموش",
                            _ => v,
                        }
                    } else {
                        "—"
                    },
                    c.muted,
                    6,
                )
            }
        }
        let failure = a
            .active
            .as_ref()
            .and_then(|(_, s)| s.wireguard.as_ref())
            .and_then(|wg| wg.failure())
            .map(|(kind, code)| {
                format!(
                    "WireGuard · {kind:?}  {}     اتصال را متوقف و مسیر سرور را بررسی کنید",
                    code.map(|v| v.to_string()).unwrap_or_default()
                )
            });
        let tooltip = match a.hover {
            Hit::Test => "آزمون همه  T    ·    انتخاب بهترین با آزمون تازه  B  یا  Shift + کلیک",
            Hit::CheckUdp => "آزمون UDP پروفایل انتخابی   F4",
            Hit::Theme => "تغییر پوسته",
            Hit::Uplink => "انتخاب رابط خروجی سرور پیش از اتصال  ·  U",
            Hit::Edit => "ویرایش پروفایل انتخاب‌شده   F7",
            Hit::Refresh => "بازخوانی",
            Hit::Archive => "انتقال نسخهٔ رمزگذاری‌شدهٔ داده‌های فعلی به کتابخانهٔ Rust",
            Hit::Page(i) => [
                "پروفایل‌ها",
                "مسیریابی",
                "تنظیمات",
                "برنامه‌ها",
                "افزودن لینک و اشتراک‌ها   F6",
            ][i],
            Hit::Probe(_) => "آزمون پینگ، جیتر و افت بسته با ICMP",
            Hit::ModeSplit => "تغییر حالت همهٔ برنامه‌های فهرست   M",
            Hit::Restore if a.lease.is_some() => "توقف پروکسی سیستم و ادامهٔ اتصال محلی",
            Hit::Restore => "بازیابی دستی پس از بسته شدن ناگهانی برنامه",
            Hit::Group => "نمایش گروه بعدی",
            Hit::Sort(_) => "مرتب‌سازی صعودی",
            _ => failure.as_deref().unwrap_or(&a.status),
        };
        self.text(178, h - 34, w - 201, tooltip, c.muted, 0);
        self.text(
            20,
            h - 34,
            148,
            if a.lease.is_some() {
                "پروکسی سیستم فعال"
            } else {
                "بازیابی پروکسی"
            },
            c.muted,
            6,
        )
    }
}
