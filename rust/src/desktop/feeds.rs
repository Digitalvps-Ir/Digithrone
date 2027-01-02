//! Native manual subscription actions. The URL never goes in the app status or search box.
use super::*;
use digithrone::library::feeds::Job;
use zeroize::Zeroizing;
pub(super) const LINK: i32 = 4572;

pub(super) fn input(hwnd: HWND, l: Layout, dpi: f32, font: HFONT) -> bool {
    let px = |v: i32| (v as f32 * dpi).round() as i32;
    unsafe {
        let edit = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32 | ES_PASSWORD as u32,
            px(36),
            px(l.top + 49),
            px(l.w - 72),
            px(26),
            hwnd,
            LINK as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
        if edit.is_null() {
            return false;
        }
        SendMessageW(edit, WM_SETFONT, font as usize, 1);
        // Allow a sentinel character so pasting an oversized URL cannot fetch a truncated token.
        SendMessageW(edit, EM_SETLIMITTEXT, 8193, 0);
        SetFocus(edit);
        true
    }
}
pub(super) fn end(hwnd: HWND, submit: bool) -> Option<Zeroizing<String>> {
    unsafe {
        let edit = GetDlgItem(hwnd, LINK);
        if edit.is_null() {
            return None;
        }
        let result = if submit {
            let mut buf = Zeroizing::new(vec![0u16; 8194]);
            let n = GetWindowTextW(edit, buf.as_mut_ptr(), 8194);
            String::from_utf16(&buf[..n.max(0) as usize])
                .ok()
                .map(Zeroizing::new)
        } else {
            None
        };
        SetWindowTextW(edit, w!(""));
        SetFocus(hwnd);
        DestroyWindow(edit);
        result
    }
}
impl App {
    pub(super) fn submit_link(&mut self, link: Zeroizing<String>) {
        if (link.starts_with("https://") || link.starts_with("http://"))
            && !digithrone::import::http_proxy_link(&link)
        {
            self.run_feed(Job::new(&self.db, link), false);
            return;
        }
        let profile = match digithrone::library::import_link(&self.db, &link) {
            Ok(p) => p,
            Err(e) => {
                self.status = e.into();
                return;
            }
        };
        let key = profile.id;
        self.db.profiles.insert(key, profile);
        self.rebuild();
        self.tab(0);
        self.index = self.rows.iter().position(|v| *v == key).unwrap_or(0);
        self.offset = self.index;
        self.status = "پروفایل محلی اضافه شد".into();
    }
    pub(super) fn schedule_feed(&mut self) -> bool {
        if self.busy()
            || self.modal
            || self.active.is_some()
            || self.capture.is_some()
            || self.lease.is_some()
            || self.enter_link
            || self.buffer.is_some()
            || self.searching
        {
            return false;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let Some(id) = digithrone::library::feeds::due(&self.db, &self.feed_attempts, now) else {
            return false;
        };
        self.feed_attempts.insert(id, now);
        self.run_feed(Job::existing(&self.db, id), true);
        true
    }
    fn run_feed(&mut self, job: Result<Job>, scheduled: bool) {
        let job = match job {
            Ok(job) => job,
            Err(e) => {
                self.status = e.into();
                return;
            }
        };
        let (tx, rx) = mpsc::channel();
        self.feed_work = Some(rx);
        self.status = "در حال دریافت و اعتبارسنجی اشتراک…".into();
        thread::spawn(move || {
            let id = job.group();
            let check = if scheduled {
                job.check_schedule()
            } else {
                Ok(job)
            };
            let _ = tx.send((id, check.and_then(Job::update)));
        });
    }
    pub(super) fn feed_event(&mut self, hwnd: HWND, l: Layout, dpi: f32, hit: Hit) {
        if self.active.is_some() || self.busy() {
            self.status = "پس از پایان اتصال یا آزمون، اشتراک را تغییر دهید".into();
            return;
        }
        if hit == Hit::AddFeed {
            self.enter_link = input(hwnd, l, dpi, self.fonts.faces[3]);
            self.status = if self.enter_link {
                "یک لینک کانفیگ یا اشتراک HTTPS وارد کنید. ثبت با Enter و لغو با Esc"
            } else {
                "کادر ورود لینک باز نشد"
            }
            .into();
            return;
        }
        let Some(&id) = self.db.feed_urls.keys().nth(self.index) else {
            self.status = "ابتدا یک اشتراک اضافه کنید".into();
            return;
        };
        let job = Job::existing(&self.db, id);
        if hit == Hit::UpdateFeed {
            self.run_feed(job, false);
            return;
        }
        if hit == Hit::ScheduleFeed {
            if !self.db.feed_revisions.contains_key(&id) {
                self.status = "ابتدا اشتراک انتخاب‌شده را یک‌بار به‌روزرسانی کنید".into();
                return;
            }
            let on = !self.db.hourly.contains(&id);
            self.status = match digithrone::library::feeds::schedule(&self.db, id, on) {
                Ok(()) if on => {
                    self.db.hourly.insert(id);
                    "دریافت ساعتی برای این اشتراک فعال شد".into()
                }
                Ok(()) => {
                    self.db.hourly.remove(&id);
                    "دریافت خودکار این اشتراک متوقف شد".into()
                }
                Err(e) => e.into(),
            };
            return;
        }
        if !self.db.feed_revisions.contains_key(&id) {
            self.status = "نسخهٔ محلی برای بازنشانی وجود ندارد".into();
            return;
        }
        let text = if id < 0 {
            "اشتراک و پروفایل‌های آن از نسخهٔ Rust حذف شوند؟"
        } else {
            "نسخهٔ محلی این اشتراک کنار گذاشته شود و اطلاعات پایه بازگردد؟"
        };
        if unsafe {
            MessageBoxW(
                hwnd,
                wide(text).as_ptr(),
                w!("DigiThrone"),
                MB_RTLREADING | MB_RIGHT | MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
            )
        } == IDYES
        {
            self.status = match job
                .and_then(Job::reset)
                .and_then(|_| self.sync_feed(id, l.visible(), true))
            {
                Ok(()) => "کتابخانهٔ محلی به‌روزرسانی شد".into(),
                Err(e) => e.into(),
            }
        }
    }
    // A feed response must not change the user's active route, tab, search, or
    // unrelated measurements. Explicit Refresh is the only full reload here.
    fn sync_feed(&mut self, id: i64, visible: usize, reset: bool) -> Result<()> {
        let mut next = installed()?;
        if next.feed_revisions.contains_key(&id) == reset
            || self
                .db
                .feed_urls
                .get(&id)
                .is_some_and(|url| (!reset || id >= 0) && next.feed_urls.get(&id) != Some(url))
            || next.profiles.values().any(|p| {
                p.group == id
                    && self
                        .db
                        .profiles
                        .get(&p.id)
                        .is_some_and(|old| old.group != id)
            })
        {
            return Err("منبع اشتراک تغییر کرده است. بازخوانی کنید");
        }
        let pins = digithrone::library::pins()?;
        let cursor = (self.index, self.offset);
        let old_pos = if self.page == 0 {
            cursor
        } else {
            self.profile_cursor
        };
        let chosen = self.rows.get(old_pos.0).copied();
        let current_feed = self.db.feed_urls.keys().nth(self.index).copied();
        self.db.profiles.retain(|key, p| {
            if p.group != id {
                return true;
            }
            if !next
                .profiles
                .get(key)
                .is_some_and(|new| new.fingerprint() == p.fingerprint())
            {
                self.scores.remove(key);
                self.udp_results.remove(key);
            }
            false
        });
        self.db
            .profiles
            .extend(next.profiles.into_iter().filter(|(_, p)| p.group == id));
        self.db.feed_urls.remove(&id);
        self.db.feed_revisions.remove(&id);
        self.feed_attempts.remove(&id);
        if next.hourly.contains(&id) {
            self.db.hourly.insert(id);
        } else {
            self.db.hourly.remove(&id);
        }
        self.db.groups.remove(&id);
        if let Some(url) = next.feed_urls.remove(&id) {
            self.db.feed_urls.insert(id, url);
        }
        if let Some(rev) = next.feed_revisions.remove(&id) {
            self.db.feed_revisions.insert(id, rev);
        }
        if let Some(name) = next.groups.remove(&id) {
            self.db.groups.insert(id, name);
        }
        if self.group == Some(id) && !self.db.groups.contains_key(&id) {
            self.group = None;
        }
        self.pins = pins;
        self.reindex();
        let pos = chosen
            .and_then(|key| self.rows.iter().position(|k| *k == key))
            .unwrap_or(0);
        self.profile_cursor = (
            pos,
            old_pos.1.min(pos).max((pos + 1).saturating_sub(visible)),
        );
        (self.index, self.offset) = if self.page == 0 {
            self.profile_cursor
        } else {
            cursor
        };
        if self.page == 4 {
            let focus = if !reset && id < 0 && current_feed.is_none() {
                Some(id)
            } else {
                current_feed
            };
            if let Some(pos) = self.db.feed_urls.keys().position(|key| Some(*key) == focus) {
                self.index = pos;
            }
        }
        self.select(self.index, visible);
        Ok(())
    }
    pub(super) fn poll_feed(&mut self, visible: usize) -> bool {
        let Some(rx) = &self.feed_work else {
            return false;
        };
        let result = match rx.try_recv() {
            Ok((id, result)) => result.map(|n| (id, n)),
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err("دریافت اشتراک متوقف شد"),
        };
        self.feed_work = None;
        self.status = match result {
            Ok((id, n)) => match self.sync_feed(id, visible, false) {
                Ok(()) => {
                    format!("اشتراک با {} پروفایل به‌روزرسانی شد", typography::count(n))
                }
                Err(e) => e.into(),
            },
            Err(e) => e.into(),
        };
        true
    }
}
