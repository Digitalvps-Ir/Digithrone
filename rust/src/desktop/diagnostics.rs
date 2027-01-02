//! Pulse session details. Reads existing counters only, never probes an address.
use super::*;
use digithrone::library::tuning::Tuning;
pub(super) const COUNT: usize = 11;
pub(super) fn numeric_label(i: usize) -> &'static str {
    match i {
        3 => "اندازهٔ بستهٔ TUN  ·  1280–1500",
        4 => "آزمون هم‌زمان  ·  1–16",
        5 => "مهلت پینگ  ·  200–5000 ms",
        _ => "پورت  ·  0–65535",
    }
}
fn checked(mut v: Tuning, i: usize, n: u16) -> Result<Tuning> {
    match i {
        3 => v.mtu = n,
        4 => {
            v.workers = u8::try_from(n).map_err(|_| "تعداد آزمون‌های هم‌زمان باید بین ۱ و ۱۶ باشد")?
        }
        5 => v.timeout_ms = n,
        _ => return Err("تنظیم انتخاب‌شده قابل تغییر نیست"),
    }
    v.checked()
}
pub(super) fn volume(bytes: u64) -> String {
    let mut n = bytes as f64;
    for u in ["B", "KiB", "MiB", "GiB"] {
        if n < 1024. {
            return format!("{n:.1} {u}");
        }
        n /= 1024.;
    }
    format!("{n:.1} TiB")
}
pub(super) fn setting_label(key: &str) -> &str {
    match key {
        "vpn_mtu" => "اندازهٔ بستهٔ تونل",
        "test_concurrent" => "آزمون‌های هم‌زمان",
        "inbound_socks_port" => "پورت محلی",
        "dns_cache_capacity" => "ظرفیت کش DNS",
        "current_route_id" => "شناسهٔ مسیر",
        "split_tunnel_mode" => "تفکیک برنامه‌ها",
        "tun_engine" => "موتور تونل",
        "url_test_timeout_ms" => "مهلت آزمون نشانی",
        "ui_theme" => "پوسته",
        "ui_animations" => "حرکت‌ها",
        _ => key,
    }
}
impl App {
    pub(super) fn save_numeric(&mut self, input: &str) -> Result<()> {
        if self.page != 2 || self.section != 1 || self.in_use() {
            return Err("پیش از تغییر این گزینه، آزمون و اتصال را متوقف کنید");
        }
        let n = input.parse::<u16>().map_err(|_| "یک عدد معتبر وارد کنید")?;
        if self.index == 0 {
            digithrone::library::set_port(n)?;
            self.port = n;
        } else {
            let v = checked(self.tuning, self.index, n)?;
            v.save()?;
            self.tuning = v;
        }
        Ok(())
    }
    pub(super) fn filter_settings(&mut self, query: String) {
        let key = typography::search_key(&query);
        self.setting_keys = self
            .db
            .settings
            .keys()
            .filter(|k| {
                key.is_empty()
                    || typography::search_key(k).contains(&key)
                    || typography::search_key(setting_label(k)).contains(&key)
            })
            .cloned()
            .collect();
        self.setting_query = query;
        self.index = 0;
        self.offset = 0;
    }
    pub(super) fn profile_id(&self) -> Option<i64> {
        let row = if self.page == 0 {
            self.index
        } else {
            self.profile_cursor.0
        };
        self.active
            .as_ref()
            .map(|(id, _)| *id)
            .or_else(|| self.rows.get(row).copied())
    }
    pub(super) fn diagnostic(&self, i: usize) -> (&'static str, String) {
        let id = self.profile_id();
        let listener = self.active.as_ref().map(|(_, l)| l);
        let empty = || "—".to_string();
        let current = listener.is_some();
        let wg = listener.and_then(|l| l.wireguard.as_ref());
        match i {
            0 => (
                if current {
                    "پروفایل فعال"
                } else {
                    "پروفایل انتخابی"
                },
                id.and_then(|k| self.db.profiles.get(&k))
                    .map(|p| pulse::clean_name(&p.name))
                    .unwrap_or_else(empty),
            ),
            1 => (
                "وضعیت اتصال",
                if !current {
                    "غیرفعال"
                } else if self.capture.is_some() {
                    "تونل IPv4"
                } else if self.lease.is_some() {
                    "پروکسی سیستم"
                } else {
                    "پروکسی محلی"
                }
                .into(),
            ),
            2 => (
                "رابط تعیین‌شده برای پروفایل",
                id.and_then(|k| self.pins.get(&k))
                    .map(|p| p.2.clone())
                    .unwrap_or_else(|| "خودکار".into()),
            ),
            3 => (
                "درگاه فعال HTTP و SOCKS5",
                listener
                    .filter(|_| self.capture.is_none())
                    .map(|l| l.address.to_string())
                    .unwrap_or_else(empty),
            ),
            4 => (
                "مدت فعالیت",
                if current {
                    let s = self.history.start.elapsed().as_secs();
                    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
                } else {
                    empty()
                },
            ),
            5 => (
                "دریافت و ارسال از پروکسی",
                listener
                    .map(|l| {
                        let [d, u] = l.traffic.bytes();
                        format!("↓ {}     ↑ {}", volume(d), volume(u))
                    })
                    .unwrap_or_else(empty),
            ),
            6 => (
                "قوانین تفکیک برنامه‌ها",
                typography::count(self.app_rules.len()),
            ),
            7 => (
                "پاسخ‌های آخرین آزمون UDP",
                id.and_then(|k| self.udp_results.get(&k))
                    .map(|n| format!("{n} / {}", udp_probe::COUNT))
                    .unwrap_or_else(empty),
            ),
            8 => (
                "پینگ، جیتر و افت بستهٔ ICMP",
                id.and_then(|k| self.scores.get(&k))
                    .and_then(|q| q.as_ref().ok())
                    .map(|q| {
                        let ms =
                            |v: Option<f64>| v.map(|n| format!("{n:.1} ms")).unwrap_or_else(empty);
                        format!(
                            "{}   /   {}   /   {}",
                            ms(q.ping),
                            ms(q.jitter),
                            q.loss.map(|v| format!("{v:.1}%")).unwrap_or_else(empty)
                        )
                    })
                    .unwrap_or_else(empty),
            ),
            9 => ("اندازهٔ بستهٔ TUN", format!("{} B", self.tuning.mtu)),
            _ => (
                "تعداد بازنشانی‌های WireGuard",
                wg.map(|w| typography::count(w.resets()))
                    .unwrap_or_else(empty),
            ),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn constraints_do_not_wrap_or_target_other_controls() {
        let v = Tuning::default();
        for (i, n) in [
            (0, 1440),
            (1, 4),
            (2, 9),
            (3, 1501),
            (3, 1279),
            (4, 257),
            (4, 17),
            (5, 199),
            (5, 5001),
        ] {
            assert!(checked(v, i, n).is_err())
        }
        assert_eq!(checked(v, 3, 1380).unwrap().mtu, 1380);
        assert_eq!(checked(v, 5, 1200).unwrap().timeout_ms, 1200);
        assert_eq!(volume(1536), "1.5 KiB");
    }
}
