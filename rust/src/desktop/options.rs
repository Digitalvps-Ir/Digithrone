use super::diagnostics::volume;
use super::*;
use digithrone::experience::{Update, Usage};
use digithrone::library::usage;
impl App {
    pub(super) fn finish_session(&mut self, listener: Listener) {
        let traffic = listener.traffic.clone();
        self.rt.block_on(listener.shutdown());
        if self.usage.enabled {
            match usage(Update::Add(traffic.bytes())) {
                Ok(next) => self.usage = next,
                Err(_) => self.history_error = true,
            }
        }
    }
    pub(super) fn options(&mut self, hwnd: HWND) -> Result<&'static str> {
        if self.index == 6 {
            let contents = digithrone::experience::pac(self.port)?;
            let Some(path) = documents::pick(
                hwnd,
                "Proxy auto-configuration\0*.pac\0",
                Some("DigiThrone.pac"),
            )?
            else {
                return Ok("خروجی لغو شد");
            };
            documents::save_new(&path, &contents)?;
            return Ok("فایل PAC برای پورت ثابت ذخیره شد. تنظیمات ویندوز تغییر نکرد");
        }
        let op = match self.index {
            8 => {
                self.usage = usage(Update::Load)?;
                let rows = self
                    .usage
                    .daily
                    .iter()
                    .map(|(day, [d, u])| format!("{day}     ↓ {}     ↑ {}", volume(*d), volume(*u)))
                    .collect::<Vec<_>>();
                if rows.is_empty() {
                    return Ok("هنوز مصرفی ثبت نشده است");
                }
                // Keep the dialog inside the work area on small displays.
                for (i, chunk) in rows.chunks(10).enumerate() {
                    let caption = format!(
                        "مصرف اتصال‌های پایان‌یافته · UTC · {} / {}",
                        i + 1,
                        rows.len().div_ceil(10)
                    );
                    let action = if (i + 1) * 10 < rows.len() {
                        MB_OKCANCEL
                    } else {
                        MB_OK
                    };
                    let mut text = chunk.join("\n");
                    if action == MB_OKCANCEL {
                        text.push_str("\n\nOK   ·   نمایش روزهای پیشین")
                    }
                    if unsafe {
                        MessageBoxW(hwnd, wide(&text).as_ptr(), wide(&caption).as_ptr(), action)
                    } != IDOK
                    {
                        break;
                    }
                }
                return Ok("فقط مجموع بایت‌های پروکسی در روز پایان هر اتصال ثبت می‌شود");
            }
            _ if self.in_use() => return Err("ابتدا اتصال و آزمون‌ها را متوقف کنید"),
            7 => Update::Enable(!self.usage.enabled),
            9 => {
                if unsafe {
                    MessageBoxW(
                        hwnd,
                        w!("تمام آمار مصرف محلی پاک شود؟"),
                        w!("DigiThrone"),
                        MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION | MB_RTLREADING | MB_RIGHT,
                    )
                } != IDYES
                {
                    return Ok("پاک‌سازی لغو شد");
                }
                Update::Clear
            }
            _ => return Err("گزینه معتبر نیست"),
        };
        let next: Usage = usage(op)?;
        self.usage = next;
        self.history_error = false;
        Ok(if self.index == 9 {
            "آمار مصرف پاک شد"
        } else if self.usage.enabled {
            "ثبت مجموع مصرف روزانه روشن شد. نشانی مقصد ذخیره نمی‌شود"
        } else {
            "ثبت مصرف متوقف شد. می‌توانید سابقه را هم پاک کنید"
        })
    }
    pub(super) fn pick_best(&mut self) {
        if self.in_use() || self.page != 0 || self.rows.is_empty() {
            self.status = "برای انتخاب خودکار، فهرست را در وضعیت قطع و بدون آزمون باز کنید".into();
            return;
        }
        self.test(None);
        self.candidates = self
            .pending
            .intersection(&self.supported)
            .copied()
            .collect();
        self.status = "آزمون و انتخاب بر اساس افت، پینگ و جیتر · اتصال خودکار انجام نمی‌شود".into()
    }
    pub(super) fn select_best(&mut self, visible: usize) {
        let candidates = std::mem::take(&mut self.candidates);
        if candidates.is_empty() || self.page != 0 || self.in_use() {
            return;
        }
        let result = digithrone::experience::best(
            self.rows
                .iter()
                .filter(|id| candidates.contains(*id))
                .filter_map(|id| Some((*id, *self.scores.get(id)?.as_ref().ok()?))),
        );
        if let Some(i) = result.and_then(|id| self.rows.iter().position(|v| *v == id)) {
            self.select(i, visible);
            self.status = "بهترین نتیجهٔ ICMP انتخاب شد. برای اتصال Enter بزنید".into()
        } else {
            self.status = "نمونهٔ کامل برای انتخاب خودکار کافی نیست".into()
        }
    }
}
