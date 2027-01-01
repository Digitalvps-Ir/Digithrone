//! Native Win32 shell. The UI owns the snapshot and the lifetime of its local listener.
use digithrone::{
    policy::{Quality, paths},
    store::{Result, Snapshot},
    transport::{self, Listener},
    windows::{installed, measure},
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

const BG: u32 = 0x1c1511;
const MUTED: u32 = 0xc0aa98;
const WHITE: u32 = 0xfff7ed;
const LINE: u32 = 0x352b23;
const ACTIVE: u32 = 0x3e3520;
const TEAL: u32 = 0xcce451;
const HEADER: i32 = 118;
const STEP: i32 = 42;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
type Sample = (i64, Result<Quality>);
struct App {
    db: Snapshot,
    rt: Runtime,
    active: Option<(i64, Listener)>,
    page: usize,
    index: usize,
    offset: usize,
    scores: BTreeMap<i64, Result<Quality>>,
    rx: Option<Receiver<Sample>>,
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
        Ok(Self {
            db,
            rt,
            page: 0,
            index: 0,
            offset: 0,
            active: None,
            scores: BTreeMap::new(),
            rx: None,
            status: "Read-only snapshot   /   No Windows network changes".into(),
        })
    }
    fn count(&self) -> usize {
        match self.page {
            0 => self.db.profiles.len(),
            1 => self.db.routes.len(),
            _ => self.db.settings.len(),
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
        self.page = i;
        self.index = 0;
        self.offset = 0;
    }
    fn toggle(&mut self) {
        if let Some((_, s)) = self.active.take() {
            self.rt.block_on(s.shutdown());
            self.status = "Local listener stopped".into();
            return;
        }
        if self.page != 0 {
            return;
        }
        let Some(p) = self.db.profiles.values().nth(self.index) else {
            return;
        };
        if p.protocol == "wireguard" {
            self.status = match digithrone::wireguard::Peer::from_profile(p) {
                Ok(_) => "WireGuard parsed locally   /   Connection not tested",
                Err(e) => e,
            }
            .into();
            return;
        }
        match transport::config(p).and_then(|c| {
            self.rt
                .block_on(Listener::bind(c))
                .map_err(|_| "Could not bind a loopback port")
        }) {
            Err(e) => self.status = e.into(),
            Ok(s) => {
                self.active = Some((p.id, s));
                self.status = "TCP only   /   No TUN, system proxy or routing rules".into()
            }
        }
    }
    fn test(&mut self) {
        if self.rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.scores.clear();
        let hosts: Vec<_> = self
            .db
            .profiles
            .values()
            .map(|p| (p.id, p.endpoint()))
            .collect();
        let workers = hosts.len().clamp(1, 4);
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
                    let result = host.and_then(|s| measure(&s));
                    if sender.send((id, result)).is_err() {
                        break;
                    }
                }
            });
        }
        self.status = "Testing original endpoints over the current IPv4 route".into();
    }
    fn poll(&mut self) -> bool {
        if let Some(rx) = self.rx.as_ref() {
            let mut changed = false;
            loop {
                match rx.try_recv() {
                    Ok((i, q)) => {
                        self.scores.insert(i, q);
                        changed = true
                    }
                    Err(mpsc::TryRecvError::Empty) => return changed,
                    Err(_) => {
                        self.rx = None;
                        self.status = "Endpoint ICMP   /   Not a tunnel health check".into();
                        return true;
                    }
                }
            }
        }
        false
    }
    fn refresh(&mut self) {
        if self.active.is_some() || self.rx.is_some() {
            self.status = "Stop the listener and finish testing before refresh".into();
            return;
        }
        match installed() {
            Ok(db) => {
                self.db = db;
                self.scores.clear();
                self.tab(0);
                self.status = "Snapshot refreshed".into()
            }
            Err(e) => self.status = e.into(),
        }
    }
}
struct Canvas {
    dc: HDC,
    scale: f32,
    fonts: [HFONT; 3],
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
            let b = CreateSolidBrush(color);
            FillRect(self.dc, &self.rect(x, y, w, h), b);
            DeleteObject(b);
        }
    }
    fn text(&self, x: i32, y: i32, width: i32, txt: &str, color: u32, font: usize) {
        if width <= 0 {
            return;
        }
        unsafe {
            let mut bounds = self.rect(x, y, width, 28);
            let old = SelectObject(self.dc, self.fonts[font]);
            SetTextColor(self.dc, color);
            DrawTextW(
                self.dc,
                wide(txt).as_ptr(),
                -1,
                &mut bounds,
                DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            SelectObject(self.dc, old);
        }
    }
    fn draw(&self, a: &App, w: i32, h: i32, visible: usize) {
        self.fill(0, 0, w + 1, h + 1, BG);
        self.fill(24, 19, 4, 22, TEAL);
        self.text(38, 15, 145, "DigiThrone", WHITE, 2);
        for (i, name) in ["Profiles", "Routing", "Settings"].into_iter().enumerate() {
            let x = 190 + i as i32 * 100;
            self.text(x, 16, 90, name, if i == a.page { TEAL } else { MUTED }, 1);
            if i == a.page {
                self.fill(x, 55, 58, 2, TEAL)
            }
        }
        self.text(w - 195, 16, 170, "RUST    /    PREVIEW", MUTED, 0);
        self.fill(0, 57, w, 1, LINE);
        let title = match a.page {
            0 => "Profiles",
            1 => "Routing",
            _ => "Setting keys",
        };
        self.text(24, 74, 210, &format!("{title}   {}", a.count()), WHITE, 1);
        if a.page == 0 {
            for (x, label) in [
                (w - 430, "Protocol"),
                (w - 270, "Ping"),
                (w - 182, "Jitter"),
                (w - 96, "Loss"),
            ] {
                self.text(x, 74, 100, label, MUTED, 0);
            }
        } else if a.page == 1 {
            let n = paths(&a.db)
                .ok()
                .and_then(|p| p["rules"].as_array().map(Vec::len))
                .unwrap_or(0);
            self.text(
                235,
                74,
                w - 255,
                &format!(
                    "Split Apps    {}       /       Interface rules    {n}",
                    a.db.settings
                        .get("split_tunnel_mode")
                        .map_or("off", String::as_str)
                ),
                MUTED,
                0,
            );
        } else {
            self.text(
                260,
                74,
                w - 290,
                "Only non-sensitive values are shown",
                MUTED,
                0,
            )
        }
        for (row, i) in (a.offset..a.count()).take(visible).enumerate() {
            let y = HEADER + row as i32 * STEP;
            if i == a.index {
                self.fill(12, y, w - 24, STEP - 2, ACTIVE);
                self.fill(12, y, 3, STEP - 2, TEAL)
            } else {
                self.fill(24, y + STEP - 2, w - 48, 1, LINE)
            }
            match a.page {
                0 => {
                    let p = a.db.profiles.values().nth(i).unwrap();
                    let running = a.active.as_ref().is_some_and(|(id, _)| *id == p.id);
                    self.text(
                        25,
                        y + 6,
                        w - 467,
                        &p.name,
                        if running { TEAL } else { WHITE },
                        1,
                    );
                    self.text(
                        w - 430,
                        y + 6,
                        150,
                        match p.protocol.as_str() {
                            "wireguard" => "WireGuard",
                            "shadowsocks" => "Shadowsocks",
                            "xrayvless" => "VLESS",
                            "vmess" => "VMess",
                            v => v,
                        },
                        MUTED,
                        0,
                    );
                    let mut values = ["—".to_string(), "—".to_string(), "—".to_string()];
                    match a.scores.get(&p.id) {
                        Some(Ok(q)) => {
                            for (j, x) in [q.ping, q.jitter, q.loss].iter().enumerate() {
                                if let Some(x) = x {
                                    values[j] = if j == 2 {
                                        format!("{x:.0}%")
                                    } else {
                                        format!("{x:.1} ms")
                                    }
                                }
                            }
                        }
                        Some(Err(_)) => values[0] = "N/A".into(),
                        None if a.rx.is_some() => values[0] = "…".into(),
                        _ => (),
                    }
                    for (j, x) in [w - 270, w - 182, w - 96].into_iter().enumerate() {
                        self.text(x, y + 6, 81, &values[j], WHITE, 0)
                    }
                }
                1 => {
                    let (id, r) = a.db.routes.iter().nth(i).unwrap();
                    let active = a.db.settings.get("current_route_id") == Some(&id.to_string());
                    self.text(25, y + 6, w - 285, &r.name, WHITE, 1);
                    if active {
                        self.text(w - 260, y + 6, 138, "Saved route", TEAL, 0)
                    }
                    self.text(
                        w - 120,
                        y + 6,
                        98,
                        &format!("{} rules", r.rule_count),
                        MUTED,
                        0,
                    );
                }
                _ => {
                    let (k, v) = a.db.settings.iter().nth(i).unwrap();
                    self.text(25, y + 6, w - 246, k, WHITE, 0);
                    let value = match k.as_str() {
                        "vpn_mtu"
                        | "test_concurrent"
                        | "inbound_socks_port"
                        | "dns_cache_capacity"
                        | "current_route_id"
                        | "split_tunnel_mode"
                        | "tun_engine"
                        | "url_test_timeout_ms" => v,
                        _ if v == "true" || v == "false" => v,
                        _ => "—",
                    };
                    self.text(w - 209, y + 6, 185, value, MUTED, 0)
                }
            }
        }
        self.fill(0, h - 88, w, 1, LINE);
        let state = match &a.active {
            Some((_, s)) => format!("SOCKS5  +  HTTP CONNECT     {}", s.address),
            None => "Local proxy off".to_string(),
        };
        self.text(
            24,
            h - 77,
            w - 396,
            &state,
            if a.active.is_some() { TEAL } else { WHITE },
            1,
        );
        self.text(24, h - 47, w - 396, &a.status, MUTED, 0);
        self.text(w - 362, h - 59, 80, "Refresh", MUTED, 0);
        self.text(
            w - 272,
            h - 59,
            90,
            if a.rx.is_some() {
                "Testing…"
            } else {
                "Test all"
            },
            TEAL,
            1,
        );
        let wg = a.page == 0
            && a.db
                .profiles
                .values()
                .nth(a.index)
                .is_some_and(|p| p.protocol == "wireguard");
        let can = wg
            || a.active.is_some()
            || (a.page == 0
                && a.db
                    .profiles
                    .values()
                    .nth(a.index)
                    .is_some_and(|p| transport::config(p).is_ok()));
        self.fill(w - 182, h - 64, 158, 38, if can { TEAL } else { LINE });
        self.text(
            w - 161,
            h - 59,
            137,
            if a.active.is_some() {
                "Stop local"
            } else if wg {
                "Check config"
            } else if can {
                "Start local"
            } else {
                "Preview only"
            },
            if can { BG } else { MUTED },
            1,
        )
    }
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
        if msg == WM_DESTROY {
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
        if !matches!(
            msg,
            WM_SIZE
                | WM_GETMINMAXINFO
                | WM_KEYDOWN
                | WM_LBUTTONUP
                | WM_MOUSEWHEEL
                | WM_TIMER
                | WM_PAINT
        ) {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let Ok(mut a) = (*ptr).try_borrow_mut() else {
            return 0;
        };
        let dpi = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect);
        let unit = |x: i32| (x as f32 / dpi).round() as i32;
        let (w, h) = (unit(rect.right), unit(rect.bottom));
        let visible = ((h - HEADER - 88) / STEP).max(1) as usize;
        let idx = a.index;
        let testing = a.rx.is_some();
        match msg {
            WM_GETMINMAXINFO => {
                (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                    x: (740. * dpi) as i32,
                    y: (360. * dpi) as i32,
                };
                return 0;
            }
            WM_SIZE => a.select(idx, visible),
            WM_TIMER => {
                let changed = a.poll();
                if a.rx.is_none() {
                    KillTimer(hwnd, 1);
                }
                if !changed {
                    return 0;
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
                    let next = (a.page + 1) % 3;
                    a.tab(next)
                }
                13 => a.toggle(),
                84 => a.test(),
                82 => a.refresh(),
                _ => return 0,
            },
            WM_LBUTTONUP => {
                let x = unit(lp as i16 as i32);
                let y = unit((lp >> 16) as i16 as i32);
                if (8..56).contains(&y) && (185..485).contains(&x) {
                    a.tab(((x - 185) / 100) as usize)
                } else if (HEADER..HEADER + visible as i32 * STEP).contains(&y) {
                    let i = a.offset + ((y - HEADER) / STEP) as usize;
                    if i < a.count() {
                        a.select(i, visible)
                    }
                } else if (h - 64..h - 26).contains(&y) {
                    if (w - 182..w - 24).contains(&x) {
                        a.toggle()
                    } else if (w - 280..w - 191).contains(&x) {
                        a.test()
                    } else if (w - 370..w - 284).contains(&x) {
                        a.refresh()
                    }
                }
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dest = BeginPaint(hwnd, &mut ps);
                let dc = CreateCompatibleDC(dest);
                let bmp = CreateCompatibleBitmap(dest, rect.right, rect.bottom);
                let prev = SelectObject(dc, bmp);
                SetBkMode(dc, TRANSPARENT as i32);
                let fonts = [(14, 400), (15, 600), (21, 600)].map(|(sz, weight)| {
                    CreateFontW(
                        -(sz as f32 * dpi).round() as i32,
                        0,
                        0,
                        0,
                        weight,
                        0,
                        0,
                        0,
                        1,
                        0,
                        0,
                        5,
                        0,
                        w!("Segoe UI"),
                    )
                });
                let canvas = Canvas {
                    dc,
                    scale: dpi,
                    fonts,
                };
                canvas.draw(&a, w, h, visible);
                BitBlt(dest, 0, 0, rect.right, rect.bottom, dc, 0, 0, SRCCOPY);
                SelectObject(dc, prev);
                DeleteObject(bmp);
                for font in fonts {
                    DeleteObject(font);
                }
                DeleteDC(dc);
                EndPaint(hwnd, &ps);
                return 0;
            }
            _ => return 0,
        }
        if a.rx.is_some() && !testing {
            SetTimer(hwnd, 1, 200, None);
        }
        InvalidateRect(hwnd, null(), 0);
        0
    }
}
pub fn run() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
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
        let name = w!("DigiThrone.Rust.Desktop");
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hInstance: instance,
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
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            sz(940),
            sz(580),
            null_mut(),
            null_mut(),
            instance,
            std::ptr::from_ref(&app).cast(),
        );
        if hwnd.is_null() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let mut a = app.into_inner();
        if let Some((_, listener)) = a.active.take() {
            a.rt.block_on(listener.shutdown());
        }
    }
}
