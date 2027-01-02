//! Native Pulse model. Locations are declared by profiles, never inferred from traffic.
use std::{
    collections::{BTreeMap, VecDeque},
    sync::LazyLock,
    time::Instant,
};
type Places = BTreeMap<String, [f32; 2]>;
type Coast = BTreeMap<String, Vec<[i32; 2]>>;
static NAMES: LazyLock<BTreeMap<String, [String; 2]>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../assets/names.json")).unwrap());
static WORLD: LazyLock<(Places, Coast)> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../pulse/earth.json")).unwrap());
static DOTS: LazyLock<Vec<[f32; 3]>> = LazyLock::new(|| {
    let mut dots = vec![];
    for (lat, spans) in &WORLD.1 {
        let lat = lat.parse::<i32>().unwrap();
        if lat % 2 != 0 {
            continue;
        }
        let (a, b) = (lat as f32).to_radians().sin_cos();
        let step = 2. / b;
        for &[lo, hi] in spans {
            let mut x = (lo as f32 / 10. / step).ceil() * step;
            while x <= hi as f32 / 10. {
                let (s, c) = x.to_radians().sin_cos();
                dots.push([b * s, a, b * c]);
                x += step
            }
        }
    }
    dots
});
pub fn country(saved: &str, name: &str) -> String {
    let flag = |c: char| (0x1f1e6..=0x1f1ff).contains(&(c as u32));
    let known = |k: &str| {
        let k = k.trim().to_ascii_uppercase();
        let k = match k.as_str() {
            "UK" => "GB",
            "USA" => "US",
            _ => &k,
        };
        if WORLD.0.contains_key(k) {
            return Some(k.to_string());
        }
        NAMES
            .iter()
            .find(|(_, v)| v.iter().any(|n| n.eq_ignore_ascii_case(k)))
            .map(|(k, _)| k.clone())
    };
    if let Some(k) = known(saved) {
        return k;
    }
    for v in [saved, name] {
        let mut last = None;
        for c in v.chars() {
            if flag(c) {
                let ch = (c as u32 - 127397) as u8 as char;
                if let Some(a) = last
                    && let Some(k) = known(&format!("{a}{ch}"))
                {
                    return k;
                }
                last = Some(ch)
            } else {
                last = None
            }
        }
    }
    let n = name.trim();
    if let Some(tag) = n.strip_prefix('[').and_then(|s| s.split_once(']'))
        && let Some(k) = known(tag.0)
    {
        return k;
    }
    if let Some(k) = known(n) {
        return k;
    }
    // Accept an explicit uppercase ISO code at a boundary, without treating
    // ordinary words such as "No" or "in" as country tags.
    let mut tokens = n
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty());
    let first = tokens.next().unwrap_or("");
    let last = tokens.next_back().unwrap_or("");
    for code in [first, last] {
        if code.len() == 2
            && code.bytes().all(|b| b.is_ascii_uppercase())
            && let Some(k) = known(code)
        {
            return k;
        }
    }
    let first = n.split(|c: char| !c.is_alphabetic()).next().unwrap_or("");
    if first.chars().count() > 2
        && let Some(k) = known(first)
    {
        return k;
    }
    String::new()
}
pub fn label(k: &str) -> &'static str {
    NAMES.get(k).map_or("نامشخص", |v| v[0].as_str())
}
pub fn clean_name(v: &str) -> String {
    let s: String = v
        .chars()
        .filter(|c| !(0x1f1e6..=0x1f1ff).contains(&(*c as u32)))
        .collect();
    if s.trim().is_empty() {
        v.to_string()
    } else {
        s.trim().to_string()
    }
}
pub fn flag(k: &str) -> Option<&'static [u8]> {
    include_bytes!("../assets/flags.bgra")
        .chunks_exact(4802)
        .find(|b| &b[..2] == k.as_bytes())
        .map(|b| &b[2..])
}
pub fn icon(i: usize) -> &'static [u8] {
    &include_bytes!("../assets/marks.bgra")[i * 9216..(i + 1) * 9216]
}
fn delta(a: f32, b: f32) -> f32 {
    (b - a + 180.).rem_euclid(360.) - 180.
}
#[derive(Default)]
pub struct Globe {
    from: [f32; 2],
    to: [f32; 2],
    at: Option<Instant>,
    code: String,
    cached: Option<(usize, bool)>,
    pixels: Vec<u32>,
}
fn blend(a: u32, b: u32, t: f32) -> u32 {
    let x = (t.clamp(0., 1.) * 255.) as u32;
    let y = 255 - x;
    let channel = |s: u32| ((((a >> s) & 255) * y + ((b >> s) & 255) * x) / 255) << s;
    channel(0) | channel(8) | channel(16)
}
fn point(buf: &mut [u32], size: usize, x: f32, y: f32, r: f32, color: u32) {
    let lo = |f: f32| (f - r - 1.).max(0.) as usize;
    let hi = |f: f32| ((f + r + 1.) as usize).min(size - 1);
    for j in lo(y)..=hi(y) {
        for i in lo(x)..=hi(x) {
            let d = ((i as f32 - x).powi(2) + (j as f32 - y).powi(2)).sqrt();
            let v = &mut buf[j * size + i];
            *v = blend(*v, color, r + 0.5 - d)
        }
    }
}
impl Globe {
    fn current(&self) -> [f32; 2] {
        let t = self
            .at
            .map_or(1., |s| (s.elapsed().as_secs_f32() / 0.46).min(1.));
        let k = 1. - (1. - t).powi(3);
        [
            self.from[0] + delta(self.from[0], self.to[0]) * k,
            self.from[1] + (self.to[1] - self.from[1]) * k,
        ]
    }
    pub fn focus(&mut self, code: &str, motion: bool) {
        if self.code == code && self.to != [0., 0.] {
            return;
        }
        self.from = self.current();
        self.at = (motion && self.to != [0., 0.]).then(Instant::now);
        self.to = WORLD.0.get(code).copied().unwrap_or([19., 32.]);
        self.to[1] = (self.to[1] + 4.).clamp(-80., 80.);
        self.code = code.into();
        self.cached = None
    }
    pub fn moving(&self) -> bool {
        self.at.is_some_and(|s| s.elapsed().as_millis() < 460)
    }
    pub fn render(&mut self, size: usize, light: bool) -> &[u32] {
        if self.cached == Some((size, light)) {
            return &self.pixels;
        }
        if !self.moving() {
            self.at = None;
            self.cached = Some((size, light))
        }
        let [lng, lat] = self.current();
        let (s, c) = lng.to_radians().sin_cos();
        let (u, v) = lat.to_radians().sin_cos();
        let mid = (size - 1) as f32 / 2.;
        let r = mid * 0.887;
        let bg = if light { 0xffffff } else { 0x10171f };
        self.pixels.resize(size * size, bg);
        for j in 0..size {
            let y = (mid - j as f32) / r;
            for i in 0..size {
                let x = (i as f32 - mid) / r;
                let d = (x * x + y * y).sqrt();
                let edge = (1. - d).abs() * r;
                let col = if d > 1. {
                    blend(
                        bg,
                        0x337daa,
                        0.44 * (1. - edge / (0.12 * r)).max(0.).powi(2),
                    )
                } else {
                    let z = (1. - d * d).sqrt();
                    let k =
                        (0.27 + 0.47 * y - 0.18 * x + 0.15 * z + 0.6 * d.powi(10)).clamp(0., 1.);
                    if light {
                        blend(0xc0e2f9, 0xecf7ff, k)
                    } else {
                        blend(0x05182b, 0x235b82, k)
                    }
                };
                self.pixels[j * size + i] =
                    blend(col, if light { 0x488dc1 } else { 0x67c7f5 }, 1.1 - edge)
            }
        }
        let project = |[a, b, h]: [f32; 3]| {
            let m = a * s + h * c;
            [
                mid + r * (a * c - h * s),
                mid - r * (b * v - m * u),
                b * u + m * v,
            ]
        };
        for parallel in [true, false] {
            for j in -9i32..=9 {
                let fixed = (j as f32 * 20.).to_radians();
                if parallel && j.abs() > 4 {
                    continue;
                }
                for i in -360..=360 {
                    let t = (i as f32 * 0.5).to_radians();
                    let (x, y) = if parallel {
                        (t, fixed)
                    } else {
                        (fixed, t / 2.)
                    };
                    let [px, py, z] = project([y.cos() * x.sin(), y.sin(), y.cos() * x.cos()]);
                    if z > 0.02 {
                        point(
                            &mut self.pixels,
                            size,
                            px,
                            py,
                            0.08,
                            if light { 0xa5c7e4 } else { 0x224363 },
                        )
                    }
                }
            }
        }
        for &p in DOTS.iter() {
            let [x, y, z] = project(p);
            if z > 0.015 {
                let col = if light {
                    blend(0x6399b6, 0x1767a0, z)
                } else {
                    blend(0x387397, 0x93d8ff, z)
                };
                point(
                    &mut self.pixels,
                    size,
                    x,
                    y,
                    (r * 0.0085).max(0.65) * (0.5 + 0.5 * z),
                    col,
                )
            }
        }
        if let Some([lon, lat]) = WORLD.0.get(&self.code) {
            let (a, b) = lon.to_radians().sin_cos();
            let (d, e) = lat.to_radians().sin_cos();
            let [x, y, z] = project([a * e, d, b * e]);
            if z > 0.04 {
                for (radius, color) in [
                    (0.081, 0xff5575),
                    (0.07, 0x742744),
                    (0.045, 0xffffff),
                    (0.032, 0xf52c5e),
                ] {
                    point(&mut self.pixels, size, x, y, r * radius, color)
                }
            }
        }
        &self.pixels
    }
}
pub struct History {
    pub samples: VecDeque<[f64; 2]>,
    last: Instant,
    prev: [u64; 2],
    pub start: Instant,
}
impl Default for History {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            samples: VecDeque::new(),
            prev: [0; 2],
            last: now,
            start: now,
        }
    }
}
impl History {
    pub fn tick(&mut self, bytes: [u64; 2]) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f64();
        if dt < 0.45 {
            return;
        }
        if self.samples.len() >= 60 {
            self.samples.pop_front();
        }
        self.samples.push_back(std::array::from_fn(|i| {
            bytes[i].saturating_sub(self.prev[i]) as f64 * 8. / dt / 1e6
        }));
        self.prev = bytes;
        self.last = now;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metadata() {
        assert_eq!(country("DE", "[IR] x"), "DE");
        assert_eq!(country("", "Germany 1"), "DE");
        assert_eq!(country("", "Berlin DE"), "DE");
        assert_eq!(country("", "DE-03"), "DE");
        assert_eq!(country("", "UK | London"), "GB");
        assert_eq!(country("", "test in"), "");
        assert_eq!(country("", "[NL] node"), "NL");
        assert_eq!(country("", "No specified country"), "");
        assert_eq!(country("", "\u{1f1fa}\u{1f1f8}"), "US");
        assert_eq!(label("DE"), "آلمان");
        assert_eq!(flag("IR").unwrap().len(), 4800);
        assert_eq!(icon(13).len(), 9216);
        assert!(delta(178., -177.) == 5.);
    }
    #[test]
    fn frames() {
        let mut g = Globe::default();
        for light in [false, true] {
            for size in [84, 160, 240, 360] {
                g.focus("DE", false);
                let v = g.render(size, light).to_vec();
                assert_eq!(v.len(), size * size);
                assert_eq!(v[0], if light { 0xffffff } else { 0x10171f });
                assert_eq!(v[0], v[size * size - 1]);
                g.focus("US", false);
                assert_ne!(v, g.render(size, light));
            }
        }
    }
}
