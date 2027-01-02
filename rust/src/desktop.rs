//! Native Win32 shell. The UI owns the snapshot and the lifetime of its local listener.
#[path = "udp_probe.rs"]
mod udp_probe;
use digithrone::{
    library::load as installed,
    policy::{Quality, paths},
    store::{Result, Snapshot},
    transport::{self, Listener},
    windows::measure,
};
use std::{
    collections::BTreeMap,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver},
    thread,
};
use tokio::runtime::Runtime;
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};

mod apps;
mod diagnostics;
mod documents;
mod editor;
mod feeds;
mod instance;
mod native;
mod options;
mod resolvers;
mod tray;
mod typography;
mod view;
use windows_sys::Win32::UI::{
    Controls::{EM_SETLIMITTEXT, EM_SETSEL},
    Input::KeyboardAndMouse::{GetKeyState, SetFocus, VK_CONTROL},
};
const SEARCH_ID: i32 = 103;
unsafe fn open_search(
    hwnd: HWND,
    l: Layout,
    dpi: f32,
    query: &str,
    font: HFONT,
    dns: bool,
) -> bool {
    unsafe {
        if !GetDlgItem(hwnd, SEARCH_ID).is_null() {
            return true;
        }
        let (x, width) = l.search();
        let px = |x: i32| (x as f32 * dpi).round() as i32;
        let edit = CreateWindowExW(
            if dns { 0 } else { WS_EX_RTLREADING },
            w!("EDIT"),
            wide(query).as_ptr(),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | ES_AUTOHSCROLL as u32
                | if dns { 0 } else { ES_RIGHT as u32 },
            px(x + 8),
            px(l.search_y()),
            px(width - 16),
            px(26),
            hwnd,
            SEARCH_ID as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
        if edit.is_null() {
            return false;
        }
        SendMessageW(edit, WM_SETFONT, font as usize, 1);
        SendMessageW(edit, EM_SETLIMITTEXT, 144, 0);
        SetFocus(edit);
        SendMessageW(edit, EM_SETSEL, 0, -1);
        true
    }
}

use digithrone::{
    layout::{Hit, Layout},
    pulse::{self, Globe, History},
};
use std::collections::BTreeSet;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
type Sample = (i64, Result<Quality>);
struct App {
    fonts: typography::Fonts,
    db: Snapshot,
    enter_link: bool,
    feed_work: Option<Receiver<(i64, Result<usize>)>>,
    feed_attempts: BTreeMap<i64, u64>,
    app_rules: Vec<(String, String)>,
    supported: BTreeSet<i64>,
    rows: Vec<i64>,
    pending: BTreeSet<i64>,
    codes: BTreeMap<i64, String>,
    sort: Option<usize>,
    group: Option<i64>,
    query: String,
    searching: bool,
    light: bool,
    compact: bool,
    probes: u8,
    dns: digithrone::dns::Settings,
    tuning: digithrone::library::tuning::Tuning,
    setting_query: String,
    setting_keys: Vec<String>,
    system_motion: bool,
    section: usize,
    modal: bool,
    profile_cursor: (usize, usize),
    motion: bool,
    globe: Globe,
    history: History,
    hover: Hit,
    want_system: bool,
    want_tun: bool,
    native: Option<native::Session>,
    capture: Option<digithrone::device::Device>,
    pins: digithrone::library::Pins,
    rt: Runtime,
    lease: Option<digithrone::proxy::Lease>,
    active: Option<(i64, Listener)>,
    port: u16,
    buffer: Option<String>,
    page: usize,
    index: usize,
    offset: usize,
    candidates: BTreeSet<i64>,
    usage: digithrone::experience::Usage,
    history_error: bool,
    scores: BTreeMap<i64, Result<Quality>>,
    rx: Option<Receiver<Sample>>,
    udp: Option<Receiver<(String, Option<usize>)>>,
    udp_row: Option<i64>,
    udp_results: BTreeMap<i64, usize>,
    status: String,
}
impl App {
    fn new() -> Result<Self> {
        let db = installed()?;
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|_| "Cannot initialize runtime")?;
        let mut enabled = 0i32;
        let motion = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut enabled as *mut i32).cast(),
                0,
            ) != 0
                && enabled != 0
        } && db
            .settings
            .get("ui_animations")
            .is_none_or(|v| v != "false");
        let saved = digithrone::library::appearance()?;
        let mut this = Self {
            fonts: typography::Fonts::new(unsafe { GetDpiForSystem() }.max(96)),
            app_rules: vec![],
            feed_attempts: BTreeMap::new(),
            enter_link: false,
            feed_work: None,
            system_motion: enabled != 0,
            section: 0,
            modal: false,
            profile_cursor: (0, 0),
            compact: saved.is_some_and(|x| x.compact),
            probes: saved.map_or(10, |x| x.probes),
            dns: digithrone::library::names::load()?,
            tuning: digithrone::library::tuning::Tuning::load()?,
            setting_query: String::new(),
            setting_keys: Vec::new(),
            rows: vec![],
            supported: BTreeSet::new(),
            codes: BTreeMap::new(),
            pending: BTreeSet::new(),
            group: None,
            sort: None,
            query: String::new(),
            searching: false,
            light: saved.map_or_else(
                || db.settings.get("ui_theme").is_some_and(|v| v == "light"),
                |x| x.light,
            ),
            motion: saved.map_or(motion, |x| x.motion),
            history: History::default(),
            globe: Globe::default(),
            hover: Hit::None,
            want_system: false,
            want_tun: false,
            native: None,
            capture: None,
            pins: digithrone::library::pins()?,
            db,
            rt,
            port: digithrone::library::port()?,
            buffer: None,
            page: 0,
            index: 0,
            offset: 0,
            active: None,
            lease: None,
            candidates: BTreeSet::new(),
            usage: digithrone::library::usage(digithrone::experience::Update::Load)
                .unwrap_or_default(),
            history_error: false,
            scores: BTreeMap::new(),
            rx: None,
            udp: None,
            udp_row: None,
            udp_results: BTreeMap::new(),
            status: "آمار کیفیت بر اساس ICMP مسیر ویندوز است".into(),
        };
        this.rebuild();
        if this.db.settings.contains_key("rust_route_review") {
            this.status = "مسیر ذخیره‌شده تغییر کرده است. یک مسیر را دوباره انتخاب کنید".into();
        }
        Ok(this)
    }
    fn rebuild(&mut self) {
        self.query.clear();
        self.group = None;
        self.reindex()
    }
    fn reindex(&mut self) {
        self.app_rules = apps::items(&self.db);
        self.codes = self
            .db
            .profiles
            .iter()
            .map(|(&id, p)| (id, pulse::country(&p.country, &p.name)))
            .collect();
        self.supported = self
            .db
            .profiles
            .keys()
            .copied()
            .filter(|&id| transport::for_snapshot(&self.db, id).is_ok())
            .collect();
        self.filter()
    }
    fn filter(&mut self) {
        let old_index = if self.page == 0 {
            self.index
        } else {
            self.profile_cursor.0
        };
        let selected = self.rows.get(old_index).copied();
        let q = typography::search_key(&self.query);
        self.rows = self
            .db
            .profiles
            .iter()
            .filter(|(_, p)| {
                self.group.is_none_or(|g| g == p.group)
                    && (q.is_empty()
                        || typography::search_key(&p.name).contains(&q)
                        || p.protocol.to_lowercase().contains(&q)
                        || (p.protocol == "socks" && "socks5".contains(&q))
                        || self.codes[&p.id].to_lowercase() == q
                        || typography::search_key(pulse::label(&self.codes[&p.id])).contains(&q))
            })
            .map(|(&id, _)| id)
            .collect();
        if let Some(col) = self.sort {
            let metric = |id: &i64| {
                self.scores
                    .get(id)
                    .and_then(|v| v.as_ref().ok())
                    .and_then(|v| [v.ping, v.jitter, v.loss][col])
                    .unwrap_or(f64::INFINITY)
            };
            self.rows.sort_by(|a, b| metric(a).total_cmp(&metric(b)))
        }
        self.index = selected
            .and_then(|id| self.rows.iter().position(|&n| n == id))
            .unwrap_or(0);
        self.offset = self.index.saturating_sub(2);
        self.profile_cursor = (self.index, self.offset);
    }
    fn count(&self) -> usize {
        match self.page {
            0 => self.rows.len(),
            1 => self.db.routes.len(),
            3 => self.app_rules.len(),
            4 => self.db.feed_urls.len(),
            _ => match self.section {
                0 | 2 => 3,
                1 => 12,
                3 => diagnostics::COUNT,
                5 => 15,
                _ => self.setting_keys.len(),
            },
        }
    }
    fn select(&mut self, index: usize, visible: usize) {
        self.index = index.min(self.count().saturating_sub(1));
        self.offset = self
            .offset
            .min(self.index)
            .max((self.index + 1).saturating_sub(visible));
        self.offset = self.offset.min(self.count().saturating_sub(visible));
    }
    fn tab(&mut self, i: usize) {
        if self.page == 0 {
            self.profile_cursor = (self.index, self.offset)
        }
        self.searching = false;
        self.section = 0;
        self.buffer = None;
        self.page = i;
        (self.index, self.offset) = match i {
            0 => self.profile_cursor,
            1 => (
                self.db
                    .routes
                    .keys()
                    .position(|id| {
                        self.db.settings.get("current_route_id") == Some(&id.to_string())
                    })
                    .unwrap_or(0),
                0,
            ),
            _ => (0, 0),
        };
    }
    fn system(&mut self) {
        if self.native.is_some()
            || (self.lease.is_none() && self.active.is_some() && native::idle().is_err())
        {
            self.status = "ابتدا وضعیت VPN ویندوز را بررسی کنید".into();
            return;
        }
        if self.capture.is_some() {
            self.status = "برای تغییر پروکسی سیستم ابتدا TUN را متوقف کنید".into();
            return;
        }
        use digithrone::proxy::Lease;
        if let Some(lease) = self.lease.as_mut() {
            if let Err(e) = lease.restore() {
                self.status = e.into();
                return;
            }
            self.lease = None;
            self.status = "پروکسی سیستم بازگردانده شد".into();
        } else if let Some((_, listener)) = &self.active {
            match Lease::enable(listener.address) {
                Ok(l) => {
                    self.lease = Some(l);
                    self.status = "پروکسی ویندوز فعال است. محافظ بازیابی آماده است".into()
                }
                Err(e) => self.status = e.into(),
            }
        } else {
            self.status = match Lease::recover() {
                Ok(true) => "اتصال مستقیم قبلی بازیابی شد",
                Ok(false) => "ابتدا پروکسی محلی را اجرا کنید",
                Err(e) => e,
            }
            .into()
        }
    }
    fn uplink(&mut self) {
        if self.busy() {
            self.status = "پس از پایان آزمون، مسیر را تغییر دهید".into();
            return;
        }
        if self.active.is_some() {
            self.status = "پیش از تغییر مسیر، اتصال فعلی را متوقف کنید".into();
            return;
        }
        if self.page != 0 {
            self.status = "ابتدا یک پروفایل انتخاب کنید".into();
            return;
        }
        let Some(p) = self
            .rows
            .get(self.index)
            .and_then(|id| self.db.profiles.get(id))
        else {
            return;
        };
        let names = match digithrone::uplink::aliases() {
            Ok(x) => x,
            Err(e) => {
                self.status = e.into();
                return;
            }
        };
        let next = match self.pins.get(&p.id).map(|v| v.2.as_str()) {
            None => names.first(),
            Some(alias) => names
                .iter()
                .position(|n| n == alias)
                .and_then(|i| names.get(i + 1)),
        };
        match digithrone::library::save_pin(p, next.map(String::as_str)) {
            Ok(pins) => {
                self.pins = pins;
                self.udp_results.remove(&p.id);
                self.status = "کارت شبکهٔ اتصال به این سرور در نسخهٔ Rust ذخیره شد".into();
            }
            Err(e) => self.status = e.into(),
        }
    }
    fn preference(&mut self, index: usize) {
        if index == 0 {
            if self.active.is_some() {
                self.status = "پیش از تغییر پورت، اتصال را متوقف کنید".into()
            } else {
                self.buffer = Some(String::new())
            }
            return;
        }
        let mut p = digithrone::library::Appearance {
            light: self.light,
            motion: self.motion,
            compact: self.compact,
            probes: self.probes,
        };
        match index {
            1 => p.light = !p.light,
            2 if self.system_motion => p.motion = !p.motion,
            2 => {
                self.status = "انیمیشن در تنظیمات ویندوز خاموش است".into();
                return;
            }
            3 => p.compact = !p.compact,
            4 => {
                p.probes = match p.probes {
                    5 => 10,
                    10 => 20,
                    _ => 5,
                }
            }
            _ => return,
        }
        match digithrone::library::save_ui(p) {
            Ok(()) => {
                self.light = p.light;
                self.motion = p.motion;
                self.compact = p.compact;
                self.probes = p.probes;
                self.status = "تنظیمات نسخهٔ Rust ذخیره شد".into()
            }
            Err(e) => self.status = e.into(),
        }
    }
    fn stop_device(&mut self) {
        if let Some(device) = self.capture.take() {
            let _ = self.rt.block_on(device.shutdown());
        }
    }
    fn toggle(&mut self) {
        if self.udp.is_some() || self.feed_work.is_some() || (self.page == 1 && self.busy()) {
            return;
        }
        if self.page == 3 || self.page == 4 {
            return;
        }
        if self.page == 2 {
            return;
        }
        if Layout::route_locked(
            self.page,
            self.active.is_some() || self.lease.is_some() || self.capture.is_some(),
        ) {
            self.status = "برای تغییر مسیر ابتدا اتصال را از صفحهٔ پروفایل‌ها متوقف کنید".into();
            return;
        }
        if self.lease.is_some() {
            self.system();
            if self.lease.is_some() {
                return;
            }
        }

        if let Some((_, s)) = self.active.take() {
            self.stop_device();
            self.finish_session(s);
            self.want_system = false;
            self.history = History::default();
            self.status = "اتصال متوقف شد".into();
            return;
        }
        if self.page == 1 {
            if let Some((&id, _)) = self.db.routes.iter().nth(self.index) {
                let key = "current_route_id".to_string();
                let previous = self.db.settings.insert(key.clone(), id.to_string());
                match digithrone::library::route::save(&self.db, id) {
                    Ok(()) => {
                        self.db.settings.remove("rust_route_review");
                        self.status = "مسیر انتخاب‌شده در کتابخانهٔ محلی ذخیره شد".into()
                    }
                    Err(e) => {
                        self.db.settings.remove(&key);
                        if let Some(old) = previous {
                            self.db.settings.insert(key, old);
                        }
                        self.status = match e {
                            "Unsupported structured routing policy" => {
                                "این مسیر ساختاریافته شرط ناسازگار دارد. مسیر قبلی حفظ شد"
                            }
                            "Unsupported or malformed rule set" => {
                                "قانون نامعتبر یا ناسازگار است. مسیر قبلی حفظ شد"
                            }
                            "Local rule set missing" => {
                                "فایل قوانین محلی پیدا نشد. مسیر قبلی حفظ شد"
                            }
                            "Unknown outbound" => {
                                "خروجی این قانون پشتیبانی نمی‌شود. مسیر قبلی حفظ شد"
                            }
                            _ => e,
                        }
                        .into()
                    }
                }
            }
            return;
        }

        let Some(p) = self
            .rows
            .get(self.index)
            .and_then(|k| self.db.profiles.get(k))
        else {
            return;
        };
        if self.native.is_some() || ((self.want_tun || self.want_system) && native::idle().is_err())
        {
            self.status = "فعال‌سازی هم‌زمان VPN ویندوز و تونل یا پروکسی سیستم ممکن نیست".into();
            return;
        }
        if self.db.settings.contains_key("rust_route_review") {
            self.status = "مسیر ذخیره‌شده تغییر کرده است. یک مسیر را دوباره انتخاب کنید".into();
            return;
        }
        if self.want_tun {
            match self
                .rt
                .block_on(digithrone::capture::start(&self.db, p.id, &self.pins))
            {
                Ok((s, dev)) => {
                    self.history = History::default();
                    self.capture = Some(dev);
                    self.active = Some((p.id, s));
                    self.status = if p.tcp_only() {
                        "TUN IPv4 · TCP"
                    } else {
                        "TUN IPv4 · TCP + UDP"
                    }
                    .into()
                }
                Err(e) => self.status = e.into(),
            }
            return;
        }
        match self.prepared(p).and_then(|(c, router, link, apps)| {
            self.rt
                .block_on(Listener::with_apps(c, Some(router), self.port, link, apps))
                .map_err(|_| "پورت محلی TCP یا پورت UDP وایرگارد در دسترس نیست")
        }) {
            Err(e) => self.status = e.into(),
            Ok(s) => {
                self.history = History::default();
                self.active = Some((p.id, s));
                self.status = if p.tcp_only() {
                    "پروکسی محلی آماده است  ·  فقط TCP"
                } else {
                    "پروکسی محلی آماده است  ·  TCP + UDP"
                }
                .into();
                if self.want_system {
                    self.system();
                    if self.lease.is_none() {
                        self.want_system = false;
                    }
                }
            }
        }
    }
    fn prepared(
        &self,
        p: &digithrone::store::Profile,
    ) -> Result<(
        transport::Backend,
        digithrone::routing::Router,
        digithrone::egress::Egress,
        Option<digithrone::tun::Apps>,
    )> {
        let mut c = transport::for_snapshot(&self.db, p.id)?;
        if self.db.settings.contains_key("rust_route_review") {
            return Err("مسیر ذخیره‌شده تغییر کرده است. یک مسیر را دوباره انتخاب کنید");
        }
        let router = digithrone::windows::router(&self.db)?;
        let (mut link, apps) = digithrone::uplink::WindowsUnderlay::prepare(
            &self.db,
            digithrone::egress::Egress::for_profile(p, &self.pins)?,
        )?;
        if p.protocol == "wireguard" && link.name().is_none() {
            let aliases = digithrone::uplink::aliases()?;
            if let [alias] = aliases.as_slice() {
                let only = digithrone::egress::Egress::select(alias)?;
                if transport::local_peer(&mut c, p, &only, None)? {
                    link = only;
                }
            }
        } else {
            transport::local_peer(&mut c, p, &link, None)?;
        }
        link.bootstrap_dns(router.dns.bootstrap.clone());
        Ok((c, router, link, apps))
    }
    fn udp_test(&mut self) {
        if self.page != 0 || self.busy() || self.active.is_some() {
            self.status = "آزمون UDP را از فهرست پروفایل‌ها و در حالت قطع اجرا کنید".into();
            return;
        }
        let Some(p) = self
            .rows
            .get(self.index)
            .and_then(|i| self.db.profiles.get(i))
        else {
            return;
        };
        if p.tcp_only() {
            self.status = "این پروفایل فقط TCP را منتقل می‌کند و آزمون UDP ندارد".into();
            return;
        }
        let (cfg, router, link, _) = match self.prepared(p) {
            Ok(v) => v,
            Err(e) => {
                self.status = e.into();
                return;
            }
        };
        let target = self.dns.udp_probe.unwrap_or(udp_probe::TARGET);
        if router.decide_udp(&shadowsocks::relay::socks5::Address::SocketAddress(target))
            != digithrone::routing::PathChoice::Proxy
        {
            self.status = "مقصد آزمون طبق قانون فعلی از پروکسی عبور نمی‌کند".into();
            return;
        }
        let name = p.name.chars().take(36).collect::<String>();
        let (tx, rx) = mpsc::channel();
        self.udp = Some(rx);
        self.udp_row = Some(p.id);
        self.udp_results.remove(&p.id);
        self.status = format!("آزمون UDP از مسیر پروفایل  ·  {name}");
        self.rt.spawn(async move {
            let Ok(listener) = Listener::on(cfg, None, 0, link).await else {
                let _ = tx.send(("راه‌اندازی پروفایل برای آزمون UDP ممکن نشد".into(), None));
                return;
            };
            let results = udp_probe::measure(&listener, target).await;
            listener.shutdown().await;
            let count = results.len();
            let text = if count == 0 {
                format!("{name}  ·  UDP  0/{}  ·  بدون پاسخ معتبر", udp_probe::COUNT)
            } else {
                let mean = results.iter().sum::<u128>() / count as u128;
                format!(
                    "{name}  ·  UDP  {count}/{}  ·  میانگین پاسخ {mean} ms",
                    udp_probe::COUNT
                )
            };
            let _ = tx.send((text, Some(count)));
        });
    }
    fn in_use(&self) -> bool {
        self.active.is_some() || self.lease.is_some() || self.capture.is_some() || self.busy()
    }
    fn save_dns(&mut self, row: usize, input: &str) {
        if self.in_use() {
            self.status = "برای تغییر DNS ابتدا اتصال و آزمون را متوقف کنید".into();
            return;
        }
        let mut next = self.dns.clone();
        match next
            .edit(row, input)
            .and_then(|_| digithrone::library::names::save(&next))
        {
            Ok(()) => {
                if self.dns != next {
                    self.udp_results.clear();
                }
                self.dns = next;
                self.status = "تنظیم DNS ذخیره شد و در اتصال بعدی به کار می‌رود".into()
            }
            Err(e) => self.status = e.into(),
        }
    }
    fn section(&mut self, n: usize) {
        self.section = n.min(5);
        if self.section == 4 {
            self.filter_settings(String::new());
        }
        self.index = 0;
        self.offset = 0;
        self.buffer = None;
    }
    fn setting(&mut self, hwnd: HWND) {
        use digithrone::library::checkpoint::{self, Action};
        match self.section {
            0 => self.preference(self.index + 1),
            1 => match self.index {
                0 => self.preference(0),
                1 => self.preference(4),
                2 => self.tab(3),
                10..=11 => self.status = self.native_action(hwnd).unwrap_or_else(|e| e).into(),
                6..=9 => self.status = self.options(hwnd).unwrap_or_else(|e| e).into(),
                _ if self.in_use() => self.status = "ابتدا اتصال و آزمون‌ها را متوقف کنید".into(),
                _ => self.buffer = Some(String::new()),
            },
            2 => {
                if self.in_use() {
                    self.status = "ابتدا اتصال و آزمون‌ها را متوقف کنید".into();
                    return;
                }
                let (action, prompt, ok) = match self.index {
                    0 => (
                        Action::Create,
                        "پشتیبان قبلی با داده‌های فعلی کتابخانهٔ Rust جایگزین شود؟ این نسخه فقط با همین حساب ویندوز قابل بازیابی است",
                        "پشتیبان رمزگذاری و صحت آن بررسی شد",
                    ),
                    1 => (
                        Action::Restore,
                        "کتابخانهٔ محلی بازیابی شود؟ وضعیت فعلی پیش از جایگزینی ذخیره و به‌روزرسانی خودکار اشتراک‌ها خاموش می‌شود",
                        "بازیابی انجام شد. به‌روزرسانی ساعتی اشتراک‌ها خاموش است",
                    ),
                    _ => (
                        Action::Undo,
                        "تغییرات پس از بازیابی کنار گذاشته شود؟ به‌روزرسانی خودکار اشتراک‌ها خاموش می‌ماند",
                        "کتابخانه به وضعیت پیش از بازیابی برگشت",
                    ),
                };
                if unsafe {
                    MessageBoxW(
                        hwnd,
                        wide(prompt).as_ptr(),
                        w!("DigiThrone"),
                        MB_RTLREADING | MB_RIGHT | MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                    )
                } != IDYES
                {
                    return;
                }
                self.status = match checkpoint::run(action) {
                    Err(e) => e,
                    Ok(()) if matches!(action, Action::Create) => ok,
                    Ok(()) => match self.reload() {
                        Ok(()) => {
                            self.tab(2);
                            self.section(2);
                            ok
                        }
                        Err(_) => {
                            "داده‌ها ذخیره شدند اما بازخوانی ممکن نشد. برنامه را دوباره باز کنید"
                        }
                    },
                }
                .into()
            }
            3 => {
                self.status =
                    "وضعیت فعلی برنامه نمایش داده می‌شود. از صفحهٔ پروفایل‌ها آزمون را اجرا کنید"
                        .into()
            }
            _ => self.status = "تنظیمات واردشده فقط خواندنی‌اند. برای جست‌وجو F را بزنید".into(),
        }
    }
    fn busy(&self) -> bool {
        self.native.is_some() || self.rx.is_some() || self.udp.is_some() || self.feed_work.is_some()
    }
    fn test(&mut self, one: Option<i64>) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.pending = self
            .rows
            .iter()
            .copied()
            .filter(|id| one.is_none_or(|k| k == *id))
            .collect();
        self.scores.retain(|id, _| !self.pending.contains(id));
        let hosts: Vec<_> = self
            .pending
            .iter()
            .filter_map(|id| self.db.profiles.get(id))
            .map(|p| (p.id, p.endpoint()))
            .collect();
        let probes = self.probes;
        let timeout_ms = self.tuning.timeout_ms;
        let workers = hosts.len().clamp(1, self.tuning.workers as usize);
        let iter = std::sync::Arc::new(std::sync::Mutex::new(hosts.into_iter()));
        for _ in 0..workers {
            let queue = iter.clone();
            let sender = tx.clone();
            thread::spawn(move || {
                loop {
                    // Release the mutex before performing a blocking probe.
                    let next = queue.lock().ok().and_then(|mut i| i.next());
                    let Some((id, host)) = next else {
                        break;
                    };
                    let result = host.and_then(|s| measure(&s, probes, timeout_ms));
                    if sender.send((id, result)).is_err() {
                        break;
                    }
                }
            });
        }
        self.status = "آزمون ICMP آدرس اصلی سرورها از مسیر فعلی ویندوز".into();
    }
    fn poll(&mut self, visible: usize) -> bool {
        if self.feed_work.is_some() {
            return self.poll_feed(visible);
        }
        if let Some(rx) = &self.udp {
            match rx.try_recv() {
                Ok((msg, result)) => {
                    self.status = msg;
                    if let (Some(id), Some(n)) = (self.udp_row, result) {
                        self.udp_results.insert(id, n);
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => self.status = "آزمون UDP متوقف شد".into(),
                Err(mpsc::TryRecvError::Empty) => return false,
            }
            self.udp = None;
            self.udp_row = None;
            return true;
        }
        if let Some(rx) = self.rx.as_ref() {
            let mut changed = false;
            loop {
                match rx.try_recv() {
                    Ok((i, q)) => {
                        self.pending.remove(&i);
                        self.scores.insert(i, q);
                        changed = true
                    }
                    Err(mpsc::TryRecvError::Empty) => return changed,
                    Err(_) => {
                        self.rx = None;
                        self.pending.clear();
                        self.status = "افت ICMP مربوط به آدرس اصلی سرور است و به‌تنهایی قطع بودن تونل را نشان نمی‌دهد".into();
                        self.select_best(visible);
                        return true;
                    }
                }
            }
        }
        false
    }
    fn reload(&mut self) -> Result<()> {
        if self.active.is_some() || self.busy() {
            return Err("پیش از بازخوانی، اتصال و آزمون‌ها را متوقف کنید");
        }
        let pins = digithrone::library::pins()?;
        let db = installed()?;
        let saved = digithrone::library::appearance()?;
        let next_tuning = digithrone::library::tuning::Tuning::load()?;
        let dns = digithrone::library::names::load()?;
        self.port = digithrone::library::port()?;
        self.dns = dns;
        self.tuning = next_tuning;
        self.light = saved.map_or_else(
            || db.settings.get("ui_theme").is_some_and(|v| v == "light"),
            |x| x.light,
        );
        self.motion = self.system_motion
            && saved.map_or_else(
                || {
                    db.settings
                        .get("ui_animations")
                        .is_none_or(|v| v != "false")
                },
                |x| x.motion,
            );
        self.compact = saved.is_some_and(|x| x.compact);
        self.probes = saved.map_or(10, |x| x.probes);
        self.pins = pins;
        self.db = db;
        self.scores.clear();
        self.rebuild();
        self.udp_results.clear();
        self.tab(0);
        Ok(())
    }
    fn refresh(&mut self) {
        self.status = match self.reload() {
            Ok(()) => "پروفایل‌ها و تنظیمات بازخوانی شدند",
            Err(e) => e,
        }
        .into()
    }
}
struct Canvas {
    dc: HDC,
    scale: f32,
    fonts: [HFONT; 6],
}
impl Canvas {
    fn px(&self, v: i32) -> i32 {
        (self.scale * v as f32).round() as i32
    }
    fn rect(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT {
            left: self.px(x),
            top: self.px(y),
            right: self.px(x + w),
            bottom: self.px(y + h),
        }
    }
    fn fill(&self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        unsafe {
            let b = CreateSolidBrush(color.swap_bytes() >> 8);
            FillRect(self.dc, &self.rect(x, y, w, h), b);
            DeleteObject(b);
        }
    }
}
fn choose(owner: HWND, executable: bool) -> Result<Option<std::path::PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut buffer = vec![0u16; 32768];
    let filters = if executable {
        wide("Applications\0*.exe\0")
    } else {
        wide("وایرگارد، لینک پروکسی یا اشتراک Base64\0*.conf;*.txt\0همهٔ فایل‌ها\0*.*\0")
    };
    let mut dlg = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: filters.as_ptr(),
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    // All buffers stay live until the modal Windows picker returns.
    unsafe {
        if GetOpenFileNameW(&mut dlg) == 0 {
            if CommDlgExtendedError() != 0 {
                return Err("پنجرهٔ انتخاب فایل باز نشد");
            }
            return Ok(None);
        }
    }
    let end = buffer
        .iter()
        .position(|v| *v == 0)
        .ok_or("مسیر معتبر نیست")?;
    Ok(Some(std::ffi::OsString::from_wide(&buffer[..end]).into()))
}
unsafe extern "system" fn window(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: the application lives through the message loop. Only the owner thread
    // dispatches messages. Avoid mutable aliases when Windows re-enters the callback.
    unsafe {
        if msg == WM_NCCREATE {
            let info = &*(lp as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, info.lpCreateParams as isize);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const std::cell::RefCell<App>;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        if msg == tray::EVENT && wp == 1 {
            tray::handle(hwnd, lp as u32);
            return 0;
        }
        if msg != 0 && msg == tray::taskbar_created() {
            tray::notify(hwnd, true);
            return 0;
        }
        if msg == WM_DESTROY {
            tray::notify(hwnd, false);
            PostQuitMessage(0);
            return 0;
        }
        if msg == WM_NCDESTROY {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        if msg == WM_ERASEBKGND {
            return 1;
        }
        if msg == WM_DPICHANGED {
            let r = &*(lp as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            return 0;
        }
        if msg == WM_CTLCOLOREDIT {
            let dc = wp as HDC;
            let light = (*ptr).try_borrow().is_ok_and(|a| a.light);
            let bg = if light { 0xfaf6f4 } else { 0x140e09 };
            SetTextColor(dc, if light { 0x342217 } else { 0xfaf6f2 });
            SetBkColor(dc, bg);
            SetDCBrushColor(dc, bg);
            return GetStockObject(DC_BRUSH) as isize;
        }
        if msg == WM_COMMAND && wp as u16 == SEARCH_ID as u16 && wp >> 16 == EN_CHANGE as usize {
            if let Ok(mut app) = (*ptr).try_borrow_mut() {
                let mut buf = [0u16; 145];
                let n = GetWindowTextW(lp as HWND, buf.as_mut_ptr(), 145);
                let query = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                if app.page == 2 && app.section == 5 {
                    return 0;
                }
                if app.page == 2 {
                    app.filter_settings(query)
                } else {
                    app.query = query;
                    app.filter();
                }
                InvalidateRect(hwnd, null(), 0);
            }
            return 0;
        }
        if !matches!(
            msg,
            WM_SIZE
                | WM_GETMINMAXINFO
                | WM_KEYDOWN
                | WM_LBUTTONUP
                | WM_MOUSEMOVE
                | WM_MOUSEWHEEL
                | WM_TIMER
                | WM_PAINT
        ) {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let Ok(mut a) = (*ptr).try_borrow_mut() else {
            return 0;
        };
        let dpi_value = GetDpiForWindow(hwnd).max(96);
        a.fonts.rescale(hwnd, dpi_value);
        let dpi = dpi_value as f32 / 96.;
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect);
        let unit = |x: i32| (x as f32 / dpi).round() as i32;
        let (w, h) = (unit(rect.right), unit(rect.bottom));
        let mut l = Layout::new(w, h, a.page);
        if a.compact {
            l.row = 32;
        }
        let visible = l.visible();
        let hit = l.hit(unit(lp as i16 as i32), unit((lp >> 16) as i16 as i32));
        if a.enter_link {
            if msg == WM_SIZE {
                let px = |v: i32| (v as f32 * dpi).round() as i32;
                MoveWindow(
                    GetDlgItem(hwnd, feeds::LINK),
                    px(36),
                    px(l.top + 49),
                    px(w - 72),
                    px(26),
                    1,
                );
            }
            if matches!(msg, WM_KEYDOWN | WM_LBUTTONUP) {
                let submit =
                    msg == WM_KEYDOWN && wp == 13 || msg == WM_LBUTTONUP && hit == Hit::AddFeed;
                let link = feeds::end(hwnd, submit);
                a.enter_link = false;
                if let Some(link) = link {
                    a.submit_link(link);
                    let mut page_layout = Layout::new(w, h, a.page);
                    if a.compact {
                        page_layout.row = 32;
                    }
                    let idx = a.index;
                    a.select(idx, page_layout.visible());
                    if a.busy() {
                        SetTimer(hwnd, 1, 500, None);
                    }
                } else {
                    a.status = "افزودن لینک لغو شد".into()
                }
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
        }
        if msg == WM_MOUSEMOVE {
            if a.hover != hit {
                a.hover = hit;
                InvalidateRect(hwnd, null(), 0);
            }
            return 0;
        }
        if msg == WM_SIZE && a.searching {
            let (x, width) = l.search();
            let px = |n: i32| (n as f32 * dpi).round() as i32;
            MoveWindow(
                GetDlgItem(hwnd, SEARCH_ID),
                px(x + 8),
                px(l.search_y()),
                px(width - 16),
                px(26),
                1,
            );
        }
        if a.page == 2 && a.section == 5 {
            if a.searching && msg == WM_MOUSEWHEEL {
                return 0;
            }
            if a.searching && matches!(msg, WM_KEYDOWN | WM_LBUTTONUP) {
                let edit = GetDlgItem(hwnd, SEARCH_ID);
                if msg == WM_KEYDOWN && wp == 13 {
                    let mut buf = [0u16; 145];
                    let n = GetWindowTextW(edit, buf.as_mut_ptr(), 145);
                    let val = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                    let idx = a.index;
                    a.save_dns(idx, &val);
                } else {
                    a.status = "ویرایش DNS لغو شد".into()
                }
                a.searching = false;
                SetFocus(hwnd);
                DestroyWindow(edit);
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            let target = match (msg, hit) {
                (WM_LBUTTONUP, Hit::Row(i)) if a.offset + i < a.count() => Some(a.offset + i),
                (WM_KEYDOWN, _) if wp == 13 && lp & (1 << 30) == 0 => Some(a.index),
                _ => None,
            };
            if let Some(idx) = target {
                a.select(idx, visible);
                if a.in_use() {
                    a.status = "پیش از تغییر DNS اتصال و آزمون‌ها را متوقف کنید".into()
                } else if (9..=12).contains(&idx) {
                    let v = if a.dns.value(idx) == "On" {
                        "Off"
                    } else {
                        "On"
                    };
                    a.save_dns(idx, v);
                } else if matches!(idx, 13 | 14) {
                    let before = a.dns.clone();
                    drop(a);
                    let result = documents::dns(hwnd, &before, idx == 14);
                    if GetWindowLongPtrW(hwnd, GWLP_USERDATA) != ptr as isize {
                        return 0;
                    }
                    let Ok(app) = (*ptr).try_borrow_mut() else {
                        return 0;
                    };
                    a = app;
                    a.status = match result {
                        Err(e) => e,
                        Ok(None) => "عملیات لغو شد",
                        Ok(Some(_)) if idx == 14 => "فایل تنظیمات DNS ذخیره شد",
                        Ok(Some(_)) if a.in_use() || a.dns != before => {
                            "وضعیت عوض شد، دوباره تلاش کنید"
                        }
                        Ok(Some(next)) => match digithrone::library::names::save(&next) {
                            Ok(()) => {
                                a.dns = next;
                                a.udp_results.clear();
                                "تنظیمات DNS برای اتصال بعدی ذخیره شد"
                            }
                            Err(e) => e,
                        },
                    }
                    .into()
                } else if idx == 0 {
                    let next = a.dns.strategy.advance();
                    a.save_dns(0, next.label())
                } else if idx == 6 {
                    let next = a.dns.query_filter.advance();
                    a.save_dns(6, next.label())
                } else {
                    if (1..=3).contains(&idx) {
                        let current = a.dns.value(idx);
                        let anchor = POINT {
                            x: ((w - 70) as f32 * dpi).round() as i32,
                            y: ((l.first + (idx.saturating_sub(a.offset) as i32 + 1) * l.row)
                                as f32
                                * dpi)
                                .round() as i32,
                        };
                        drop(a);
                        let choice = resolvers::choose_dns(hwnd, idx, &current, anchor);
                        if GetWindowLongPtrW(hwnd, GWLP_USERDATA) != ptr as isize {
                            return 0;
                        }
                        let Ok(app) = (*ptr).try_borrow_mut() else {
                            return 0;
                        };
                        a = app;
                        if a.page != 2
                            || a.section != 5
                            || a.index != idx
                            || a.in_use()
                            || a.dns.value(idx) != current
                        {
                            return 0;
                        }
                        match choice {
                            resolvers::Choice::Cancel => {
                                InvalidateRect(hwnd, null(), 0);
                                return 0;
                            }
                            resolvers::Choice::Select(s) => {
                                a.save_dns(idx, s);
                                InvalidateRect(hwnd, null(), 0);
                                return 0;
                            }
                            resolvers::Choice::Custom => {}
                        }
                    }
                    let query = a.dns.value(idx);
                    let font = a.fonts.faces[0];
                    drop(a);
                    let ok = open_search(hwnd, l, dpi, &query, font, true);
                    if let Ok(mut app) = (*ptr).try_borrow_mut() {
                        app.searching = ok;
                        app.status = if !ok {
                            "ویرایشگر در دسترس نیست"
                        } else if idx == 4 {
                            "app.example=192.0.2.1,other.example=192.0.2.2"
                        } else if idx == 5 {
                            "۲۰۰ تا ۵۰۰۰ میلی‌ثانیه"
                        } else if idx == 8 {
                            "تعداد نام‌ها از ۱ تا ۱۰۲۴، صفر برای خاموش کردن کش"
                        } else if idx == 7 {
                            "نشانی سرور DNS برای آزمون UDP، مانند 1.1.1.1:53"
                        } else if idx == 3 {
                            "1.1.1.1:53    tls://dns.example@192.0.2.1    https://1.1.1.1/dns-query"
                        } else {
                            "1.1.1.1    tls://one.one.one.one@1.1.1.1    https://1.1.1.1/dns-query"
                        }
                        .into()
                    }
                }
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
        }
        let settings_search = a.page == 2 && a.section == 4;
        let (sx, sw) = l.search();
        let search = (msg == WM_LBUTTONUP
            && settings_search
            && (sx..sx + sw).contains(&unit(lp as i16 as i32))
            && (l.search_y()..l.search_y() + 28).contains(&unit((lp >> 16) as i16 as i32)))
            || (msg == WM_LBUTTONUP && hit == Hit::Search)
            || (msg == WM_KEYDOWN && matches!(wp, 70 | 191) && (a.page == 0 || settings_search));
        if search {
            let query = if settings_search {
                a.setting_query.clone()
            } else {
                a.query.clone()
            };
            let font = a.fonts.faces[3];
            drop(a);
            let ok = open_search(hwnd, l, dpi, &query, font, false);
            if let Ok(mut app) = (*ptr).try_borrow_mut() {
                app.searching = ok;
            }
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        if a.searching && matches!(msg, WM_KEYDOWN | WM_LBUTTONUP) {
            a.searching = false;
            SetFocus(hwnd);
            DestroyWindow(GetDlgItem(hwnd, SEARCH_ID));
            if msg == WM_KEYDOWN && matches!(wp, 13 | 27 | 9) {
                if wp == 27 {
                    if settings_search {
                        a.filter_settings(String::new())
                    } else {
                        a.query.clear();
                        a.filter()
                    }
                }
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
        }
        if a.page == 4 && matches!(msg, WM_KEYDOWN | WM_LBUTTONUP) {
            let command = if msg == WM_KEYDOWN {
                if lp & (1 << 30) != 0 {
                    Hit::None
                } else {
                    match wp {
                        45 => Hit::AddFeed,
                        65 => Hit::ScheduleFeed,
                        13 => Hit::UpdateFeed,
                        46 => Hit::ResetFeed,
                        _ => Hit::None,
                    }
                }
            } else {
                hit
            };
            if matches!(
                command,
                Hit::AddFeed | Hit::UpdateFeed | Hit::ResetFeed | Hit::ScheduleFeed
            ) {
                a.feed_event(hwnd, l, dpi, command);
                if a.busy() {
                    SetTimer(hwnd, 1, 500, None);
                }
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
        }
        if msg == WM_LBUTTONUP && hit == Hit::Archive {
            if a.active.is_some() || a.busy() {
                a.status = "پیش از انتقال، آزمون‌ها و اتصال محلی را متوقف کنید".into();
            } else {
                drop(a);
                let yes = MessageBoxW(
                    hwnd,
                    w!(
                        "داده‌های رمزگذاری‌شدهٔ Stable در کتابخانهٔ جداگانهٔ Rust کپی شود؟ نسخهٔ قبلی کتابخانه جایگزین می‌شود و پروفایل‌های محلی حفظ می‌شوند. پس از انتقال، بازخوانی فقط از کتابخانهٔ Rust انجام می‌شود."
                    ),
                    w!("DigiThrone"),
                    MB_RTLREADING | MB_RIGHT | MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                ) == IDYES;
                if yes && let Ok(mut app) = (*ptr).try_borrow_mut() {
                    match digithrone::library::import_base() {
                        Ok(()) => app.refresh(),
                        Err(e) => app.status = e.into(),
                    }
                }
            }
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        let idx = a.index;
        let testing = a.busy();
        if a.buffer.is_some() && matches!(msg, WM_KEYDOWN | WM_LBUTTONUP | WM_MOUSEWHEEL) {
            if msg == WM_KEYDOWN {
                match wp {
                    27 => a.buffer = None,
                    8 => {
                        a.buffer.as_mut().unwrap().pop();
                    }
                    13 => {
                        let input = a.buffer.take().unwrap();
                        match a.save_numeric(&input) {
                            Ok(()) => {
                                a.status =
                                    "تنظیم ذخیره شد و از اجرای بعدی این عملیات اعمال می‌شود".into()
                            }
                            Err(e) => {
                                a.buffer = Some(String::new());
                                a.status = e.into()
                            }
                        }
                    }
                    48..=57 | 96..=105 => {
                        let digits = a.buffer.as_mut().unwrap();
                        if digits.len() < 5 {
                            digits.push((b'0' + (wp % 48) as u8) as char)
                        }
                    }
                    _ => (),
                }
            } else if msg == WM_LBUTTONUP {
                a.buffer = None;
            }
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        if a.page == 0
            && ((msg == WM_LBUTTONUP && hit == Hit::Edit)
                || (msg == WM_KEYDOWN && wp == 118 && lp & (1 << 30) == 0))
        {
            drop(a);
            if let Err(e) = editor::show(hwnd, ptr, visible)
                && let Ok(mut a) = (*ptr).try_borrow_mut()
            {
                a.status = e.into();
            }
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        if a.page == 0
            && a.want_tun
            && a.active.is_none()
            && ((msg == WM_LBUTTONUP && hit == Hit::Primary)
                || (msg == WM_KEYDOWN && wp == 13 && lp & (1 << 30) == 0))
        {
            if a.busy() {
                a.status = "منتظر پایان آزمون بمانید".into();
                return 0;
            }
            if MessageBoxW(
                hwnd,
                w!(
                    "تونل آزمایشی مسیرهای IPv4 ویندوز را تغییر می‌دهد. پشتیبانی UDP به سرور و نوع پروفایل بستگی دارد. IPv6 و مسیرهای اختصاصی ممکن است خارج از تونل باقی بمانند. هنگام اتصال ریموت یا استفاده از VPN دیگر فعال نکنید. ادامه می‌دهید؟"
                ),
                w!("DigiThrone Rust"),
                MB_RTLREADING | MB_RIGHT | MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
            ) != IDYES
            {
                return 0;
            }
        }
        if a.page == 3
            && (msg == WM_LBUTTONUP
                && matches!(
                    hit,
                    Hit::Primary | Hit::RemoveSplit | Hit::RestoreSplit | Hit::ModeSplit
                )
                || msg == WM_KEYDOWN && matches!(wp, 13 | 45 | 46 | 77) && lp & (1 << 30) == 0)
        {
            if a.active.is_some() || testing {
                a.status = "برای تغییر قوانین ابتدا اتصال محلی و آزمون را متوقف کنید".into();
            } else {
                let rules = digithrone::split::Rules::from_snapshot(&a.db);
                drop(a);
                let result = apps::change(
                    hwnd,
                    rules,
                    if msg == WM_LBUTTONUP {
                        hit
                    } else if wp == 77 {
                        Hit::ModeSplit
                    } else if wp == 46 {
                        Hit::RemoveSplit
                    } else {
                        Hit::Primary
                    },
                    idx,
                );
                if let Ok(mut a) = (*ptr).try_borrow_mut() {
                    match result {
                        Ok(true) => {
                            let result = a.reload();
                            a.tab(3);
                            a.status = match result {
                                Ok(()) => "قوانین برنامه‌ها ذخیره شدند",
                                Err(e) => e,
                            }
                            .into()
                        }
                        Ok(false) => (),
                        Err(e) => a.status = e.into(),
                    }
                }
            }
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        if msg == WM_KEYDOWN && wp == 46 && a.page == 0 && lp & (1 << 30) == 0 {
            if testing || a.active.is_some() {
                a.status = "پیش از حذف، اتصال و آزمون‌ها را متوقف کنید".into()
            } else if let Some(p) = a.rows.get(idx).and_then(|k| a.db.profiles.get(k)) {
                if p.id <= -(1i64 << 48) {
                    a.status = "این پروفایل متعلق به اشتراک است. بخش اشتراک‌ها را باز کنید".into()
                } else if p.id >= 0 {
                    a.status = "پروفایل‌های Stable فقط خواندنی هستند".into()
                } else {
                    let id = p.id;
                    let description =
                        wide(&format!("پروفایل «{}» از کتابخانهٔ Rust حذف شود؟", p.name));
                    drop(a);
                    let yes = MessageBoxW(
                        hwnd,
                        description.as_ptr(),
                        w!("DigiThrone"),
                        MB_RTLREADING | MB_RIGHT | MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                    ) == IDYES;
                    if yes
                        && let Ok(mut app) = (*ptr).try_borrow_mut()
                        && let Some(p) = app.db.profiles.get(&id)
                    {
                        match digithrone::library::remove_import(p) {
                            Ok(()) => app.refresh(),
                            Err(e) => app.status = e.into(),
                        }
                    }
                }
            }
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        if a.page == 0
            && ((msg == WM_KEYDOWN && wp == 73 && lp & (1 << 30) == 0)
                || (msg == WM_LBUTTONUP && hit == Hit::Import))
        {
            if a.active.is_some() || testing {
                a.status = "پیش از افزودن فایل، اتصال و آزمون‌ها را متوقف کنید".into()
            } else {
                drop(a);
                let file = choose(hwnd, false);
                let Ok(mut app) = (*ptr).try_borrow_mut() else {
                    return 0;
                };
                match file {
                    Ok(None) => return 0,
                    Err(e) => app.status = e.into(),
                    Ok(Some(ref file)) => match digithrone::library::import_file(&app.db, file) {
                        Err(e) => app.status = e.into(),
                        Ok(n) => {
                            app.status = match app.reload() {
                                Ok(()) => {
                                    format!(
                                        "{} پروفایل جدید اضافه شد. موارد تکراری نادیده گرفته شدند",
                                        typography::count(n)
                                    )
                                }
                                Err(e) => e.into(),
                            }
                        }
                    },
                }
            }
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        match msg {
            WM_GETMINMAXINFO => {
                (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                    x: (780. * dpi) as i32,
                    y: (510. * dpi) as i32,
                };
                return 0;
            }
            WM_SIZE => a.select(idx, visible),
            WM_TIMER => {
                if wp == 1 && a.capture.is_none() {
                    let stopped = a
                        .active
                        .as_ref()
                        .is_some_and(|(_, listener)| listener.stopped());
                    let lost = a.lease.as_mut().is_some_and(|lease| !lease.monitored());
                    if stopped || lost {
                        if a.lease.is_some() {
                            a.system();
                            if a.lease.is_some() {
                                InvalidateRect(hwnd, null(), 0);
                                return 0;
                            }
                        }
                        a.want_system = false;
                        if stopped {
                            if let Some((_, listener)) = a.active.take() {
                                a.finish_session(listener);
                            }
                            a.status = "پروکسی محلی متوقف شد. وضعیت سرور را بررسی کنید".into();
                        } else {
                            a.status = "محافظ از دسترس خارج شد. اتصال محلی فعال است. پروکسی سیستم را بررسی کنید".into();
                        }
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                if a.capture.as_ref().is_some_and(|d| {
                    d.stopped() || a.active.as_ref().is_none_or(|(_, s)| s.stopped())
                }) {
                    a.stop_device();
                    if let Some((_, s)) = a.active.take() {
                        a.finish_session(s);
                    }
                    a.status = "تونل متوقف شد. سرور و کارت شبکه را بررسی کنید".into();
                    InvalidateRect(hwnd, null(), 0);
                }
                if wp == 3 {
                    if a.schedule_feed() {
                        SetTimer(hwnd, 1, 500, None);
                        InvalidateRect(hwnd, null(), 0);
                    }
                    return 0;
                }
                if IsIconic(hwnd) != 0 && (wp == 2 || (!a.busy() && a.active.is_none())) {
                    if wp == 1 || wp == 2 {
                        KillTimer(hwnd, wp);
                    }
                    return 0;
                }
                if wp == 2 {
                    if !a.globe.moving() || a.page != 0 {
                        KillTimer(hwnd, 2);
                    }
                } else {
                    if let Some(bytes) = a.active.as_ref().map(|(_, s)| s.traffic.bytes()) {
                        a.history.tick(bytes)
                    }
                    let was_native = a.native.is_some();
                    if was_native {
                        a.refresh_native();
                    }
                    let changed =
                        a.poll(visible) || a.active.is_some() || (was_native && a.native.is_none());
                    if !a.busy() && a.active.is_none() {
                        KillTimer(hwnd, 1);
                    }
                    if !changed {
                        return 0;
                    }
                }
            }
            WM_MOUSEWHEEL => a.select(
                idx.saturating_add_signed(if (wp >> 16) as i16 > 0 { -3 } else { 3 }),
                visible,
            ),
            WM_KEYDOWN => match wp {
                38 => a.select(idx.saturating_sub(1), visible),
                40 => a.select(idx + 1, visible),
                33 => a.select(idx.saturating_sub(visible), visible),
                34 => a.select(idx + visible, visible),
                36 => a.select(0, visible),
                35 => a.select(usize::MAX, visible),
                9 => {
                    let next = (a.page + 1) % 5;
                    a.tab(next)
                }
                37 | 39 if a.page == 2 => {
                    let section = (a.section + if wp == 37 { 1 } else { 5 }) % 6;
                    a.section(section)
                }
                13 if a.page == 2 && lp & (1 << 30) == 0 => a.setting(hwnd),
                13 if lp & (1 << 30) == 0 => a.toggle(),
                84 => a.test(None),
                66 if a.page == 0 && lp & (1 << 30) == 0 => a.pick_best(),

                76 => a.preference(1),
                113 => a.tab(2),
                120 => {
                    a.tab(2);
                    a.section(5)
                }
                119 => {
                    a.tab(2);
                    a.section(3)
                }
                27 if settings_search && !a.setting_query.is_empty() => {
                    a.filter_settings(String::new())
                }
                114 => a.tab(3),
                117 => a.tab(4),
                27 if a.page == 4 => a.tab(0),
                115 if lp & (1 << 30) == 0 => a.udp_test(),
                27 if a.page == 3 => a.tab(1),
                27 if a.page == 2 && a.section != 0 => a.section(0),
                27 if a.page != 0 => a.tab(0),
                27 => {
                    if settings_search {
                        a.filter_settings(String::new())
                    } else {
                        a.query.clear();
                        a.filter()
                    }
                }
                82 => a.refresh(),
                85 => a.uplink(),
                _ => return 0,
            },
            WM_LBUTTONUP if hit == Hit::CheckUdp => a.udp_test(),
            WM_LBUTTONUP => match hit {
                Hit::Page(n) => a.tab(n),
                Hit::Theme => a.preference(1),
                Hit::Refresh => a.refresh(),
                Hit::Uplink => a.uplink(),
                Hit::Section(n) => a.section(n),
                Hit::Primary => a.toggle(),
                Hit::Row(i) if a.offset + i < a.count() => {
                    let k = a.offset + i;
                    a.select(k, visible);
                    if a.page == 2 {
                        a.setting(hwnd)
                    }
                }
                Hit::Probe(i) => {
                    let id = a.rows.get(a.offset + i).copied();
                    if id.is_some() {
                        a.test(id)
                    }
                }
                Hit::Test if GetKeyState(16) < 0 => a.pick_best(),
                Hit::Test => a.test(None),
                Hit::Restore => {
                    if a.active.is_none() || a.lease.is_some() {
                        a.system()
                    } else {
                        a.status = "پروکسی برای بازیابی وجود ندارد".into()
                    }
                }
                Hit::Tun if a.active.is_none() => {
                    a.want_system = false;
                    a.want_tun = true;
                    a.status = "تونل آزمایشی IPv4 با TCP و UDP به دسترسی مدیر نیاز دارد".into();
                }
                Hit::Tun | Hit::Local | Hit::System if a.capture.is_some() || hit == Hit::Tun => {
                    a.status = "برای تغییر حالت تونل، ابتدا اتصال فعلی را متوقف کنید".into();
                }
                Hit::Local | Hit::System => {
                    a.want_tun = false;
                    let system = hit == Hit::System;
                    if a.active.is_some() {
                        if system != a.lease.is_some() {
                            a.system()
                        }
                        a.want_system = a.lease.is_some()
                    } else {
                        a.want_system = system
                    }
                }
                Hit::Sort(i) => {
                    a.sort = if a.sort == Some(i) { None } else { Some(i) };
                    a.filter()
                }
                Hit::Group => {
                    let ids: BTreeSet<_> = a.db.profiles.values().map(|p| p.group).collect();
                    a.group = ids.into_iter().find(|k| a.group.is_none_or(|v| *k > v));
                    a.filter()
                }
                _ => (),
            },
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dest = BeginPaint(hwnd, &mut ps);
                let dc = CreateCompatibleDC(dest);
                let bmp = CreateCompatibleBitmap(dest, rect.right, rect.bottom);
                let prev = SelectObject(dc, bmp);
                SetBkMode(dc, TRANSPARENT as i32);
                let fonts = a.fonts.faces;
                let canvas = Canvas {
                    dc,
                    scale: dpi,
                    fonts,
                };
                canvas.draw(&mut a, l);
                if a.globe.moving() && a.page == 0 {
                    SetTimer(hwnd, 2, 16, None);
                }
                BitBlt(dest, 0, 0, rect.right, rect.bottom, dc, 0, 0, SRCCOPY);
                SelectObject(dc, prev);
                DeleteObject(bmp);
                DeleteDC(dc);
                EndPaint(hwnd, &ps);
                return 0;
            }
            _ => return 0,
        }
        if msg != WM_TIMER && (a.busy() || a.active.is_some()) {
            SetTimer(hwnd, 1, 500, None);
        }
        InvalidateRect(hwnd, null(), 0);
        0
    }
}
pub fn run() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let (_guard, class_name) = match instance::acquire() {
            Ok(Some(owner)) => owner,
            Ok(None) => return,
            Err(_) => {
                MessageBoxW(
                    null_mut(),
                    wide("دسترسی به پوشهٔ پروفایل‌ها ممکن نیست. مجوز پوشه را بررسی کنید").as_ptr(),
                    w!("DigiThrone Rust"),
                    MB_ICONERROR | MB_RTLREADING | MB_RIGHT,
                );
                return;
            }
        };
        let app = match App::new() {
            Ok(a) => std::cell::RefCell::new(a),
            Err(e) => {
                MessageBoxW(
                    null_mut(),
                    wide(e).as_ptr(),
                    w!("DigiThrone Rust"),
                    MB_ICONERROR,
                );
                return;
            }
        };
        let name = class_name.as_ptr();
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hInstance: instance,
            hIcon: LoadIconW(instance, 101usize as *const u16),
            lpszClassName: name,
            lpfnWndProc: Some(window),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            style: CS_HREDRAW | CS_VREDRAW,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return;
        }
        let sz = |n: i32| n * GetDpiForSystem() as i32 / 96;
        let hwnd = CreateWindowExW(
            0,
            name,
            w!("DigiThrone  /  Rust Preview"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            sz(1190).min(GetSystemMetrics(SM_CXSCREEN) - 40),
            sz(810).min(GetSystemMetrics(SM_CYSCREEN) - 90),
            null_mut(),
            null_mut(),
            instance,
            std::ptr::from_ref(&app).cast(),
        );
        if hwnd.is_null() {
            return;
        }
        tray::notify(hwnd, true);
        SetTimer(hwnd, 3, 60000, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN
                && msg.hwnd != hwnd
                && msg.hwnd == GetDlgItem(hwnd, feeds::LINK)
            {
                if matches!(msg.wParam, 13 | 27 | 9) {
                    SendMessageW(hwnd, WM_KEYDOWN, msg.wParam, msg.lParam);
                    continue;
                }
                if msg.wParam == 65 && GetKeyState(VK_CONTROL as i32) < 0 {
                    SendMessageW(msg.hwnd, EM_SETSEL, 0, -1);
                    continue;
                }
            }
            if msg.message == WM_KEYDOWN
                && msg.wParam == 65
                && msg.hwnd != hwnd
                && msg.hwnd == GetDlgItem(hwnd, SEARCH_ID)
                && GetKeyState(VK_CONTROL as i32) < 0
            {
                SendMessageW(msg.hwnd, EM_SETSEL, 0, -1);
                continue;
            }
            if msg.message == WM_KEYDOWN
                && msg.hwnd != hwnd
                && msg.hwnd == GetDlgItem(hwnd, SEARCH_ID)
                && matches!(msg.wParam, 13 | 27 | 9)
            {
                SendMessageW(hwnd, WM_KEYDOWN, msg.wParam, msg.lParam);
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let mut a = app.into_inner();
        a.end_native();
        a.stop_device();
        drop(a.lease.take());
        if let Some((_, listener)) = a.active.take() {
            a.finish_session(listener);
        }
    }
}
