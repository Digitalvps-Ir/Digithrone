//! Per-process typefaces. No installation or registry changes.
use super::*;
const FILES: [&[u8]; 3] = [
    include_bytes!("../../../res/font/Vazirmatn-Regular.ttf"),
    include_bytes!("../../../res/font/Vazirmatn-Medium.ttf"),
    include_bytes!("../../../res/font/Vazirmatn-SemiBold.ttf"),
];
pub(super) struct Fonts {
    resources: [HANDLE; 3],
    pub faces: [HFONT; 6],
    dpi: u32,
}
impl Fonts {
    pub fn new(dpi: u32) -> Self {
        let resources = FILES.map(|bytes| unsafe {
            let mut count = 0;
            AddFontMemResourceEx(
                bytes.as_ptr().cast(),
                bytes.len() as u32,
                null(),
                &raw mut count,
            )
        });
        Self {
            faces: Self::make(dpi, &resources),
            resources,
            dpi,
        }
    }
    fn make(dpi: u32, resources: &[HANDLE; 3]) -> [HFONT; 6] {
        let sizes = [
            (12, 400),
            (13, 500),
            (16, 600),
            (13, 400),
            (13, 500),
            (16, 600),
        ];
        let families = [
            w!("Vazirmatn"),
            w!("Vazirmatn Medium"),
            w!("Vazirmatn SemiBold"),
        ];
        std::array::from_fn(|i| {
            let (size, weight) = sizes[i];
            let family = if i >= 3 && !resources[i - 3].is_null() {
                families[i - 3]
            } else {
                w!("Segoe UI")
            };
            unsafe {
                CreateFontW(
                    -((size * dpi as i32 + 48) / 96),
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET.into(),
                    0,
                    0,
                    CLEARTYPE_QUALITY.into(),
                    0,
                    family,
                )
            }
        })
    }
    pub fn rescale(&mut self, hwnd: HWND, dpi: u32) {
        if dpi == self.dpi {
            return;
        }
        let next = Self::make(dpi, &self.resources);
        unsafe {
            if !hwnd.is_null() {
                for id in [SEARCH_ID, feeds::LINK] {
                    let edit = GetDlgItem(hwnd, id);
                    if !edit.is_null() {
                        SendMessageW(edit, WM_SETFONT, next[3] as usize, 1);
                    }
                }
            }
            for font in self.faces {
                DeleteObject(font);
            }
        }
        self.faces = next;
        self.dpi = dpi;
    }
}
impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            for font in self.faces {
                DeleteObject(font);
            }
            for h in self.resources {
                if !h.is_null() {
                    RemoveFontMemResourceEx(h);
                }
            }
        }
    }
}
// A localized heading may begin with an arrow, number, or protocol.
pub(super) fn persian(s: &str) -> bool {
    s.chars().any(|c|matches!(c,'\u{0600}'..='\u{06ff}'|'\u{0750}'..='\u{077f}'|'\u{08a0}'..='\u{08ff}'|'\u{fb50}'..='\u{fdff}'|'\u{fe70}'..='\u{fefc}') && c.is_alphabetic())
}
// Localize counts, never port numbers, endpoint addresses or names.
pub(super) fn count(n: impl std::fmt::Display) -> String {
    n.to_string()
        .chars()
        .map(|c| match c.to_digit(10) {
            Some(i) => ['۰', '۱', '۲', '۳', '۴', '۵', '۶', '۷', '۸', '۹'][i as usize],
            None => c,
        })
        .collect()
}
// Search-only normalization. Do not change stored names or credentials.
pub(super) fn search_key(s: &str) -> String {
    s.trim()
        .chars()
        .filter_map(|c| match c {
            'ك' => Some('ک'),
            'ي' | 'ى' => Some('ی'),
            '\u{0640}'
            | '\u{064b}'..='\u{065f}'
            | '\u{200c}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' => None,
            '۰'..='۹' => char::from_digit(c as u32 - '۰' as u32, 10),
            '٠'..='٩' => char::from_digit(c as u32 - '٠' as u32, 10),
            other => Some(other),
        })
        .flat_map(char::to_lowercase)
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_labels_and_search() {
        assert_eq!(count(1209), "۱۲۰۹");
        for s in [
            "↑ پینگ",
            "۲ پروفایل",
            "UDP · بدون پاسخ",
            " آلمان",
            "Wi-Fi (خانه)",
        ] {
            assert!(persian(s), "{s}");
        }
        for s in ["127.0.0.1:10808", "UDP 1/3", "۱۲۳", "42 ms", "DigiThrone"] {
            assert!(!persian(s), "{s}");
        }
        assert_eq!(search_key(" كِيـش‌۱۲٣ "), search_key("کیش123"));
        assert_eq!(search_key("VLESS-۲"), "vless-2");
    }
    #[test]
    fn private_fonts_fit_at_windows_scales() {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let mut fonts = Fonts::new(96);
            assert!(fonts.resources.iter().all(|h| !h.is_null()));
            for dpi in [96, 120, 144, 168, 192, 96] {
                fonts.rescale(null_mut(), dpi);
                for (i, &font) in fonts.faces.iter().enumerate().skip(3) {
                    let old = SelectObject(dc, font);
                    let mut face = [0u16; 64];
                    let n = GetTextFaceW(dc, 64, face.as_mut_ptr());
                    assert!(n > 0);
                    let family = String::from_utf16_lossy(&face[..n as usize]);
                    let mut tm = TEXTMETRICW::default();
                    assert_ne!(GetTextMetricsW(dc, &mut tm), 0);
                    println!(
                        "dpi={dpi} family={} weight={} height={}",
                        family.trim_end_matches('\0'),
                        tm.tmWeight,
                        tm.tmHeight
                    );
                    assert!(family.starts_with("Vazirmatn"), "{family}");
                    assert_eq!(tm.tmWeight, [400, 500, 600][i - 3]);
                    let height = if i == 3 { 26 } else { 28 };
                    assert!(tm.tmHeight <= (height * dpi as i32 + 48) / 96);
                    if i == 4 {
                        for (label, width) in [
                            ("اشتراک‌ها", 82),
                            ("به‌روزرسانی", 131),
                            ("هر ساعت  ·  خاموش", 175),
                            ("پروکسی سیستم", 85),
                            ("افزودن برنامه", 130),
                            ("پروفایل‌ها", 126),
                        ] {
                            let text = wide(label);
                            let mut sz = SIZE::default();
                            assert_ne!(
                                GetTextExtentPoint32W(
                                    dc,
                                    text.as_ptr(),
                                    text.len() as i32 - 1,
                                    &mut sz
                                ),
                                0
                            );
                            assert!(
                                sz.cx <= (width * dpi as i32 + 48) / 96,
                                "{label} width {} at {dpi}",
                                sz.cx
                            );
                        }
                    }
                    SelectObject(dc, old);
                }
            }
            DeleteDC(dc);
        }
    }
}
