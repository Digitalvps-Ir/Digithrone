//! Offline rasterization of the project's own icon set and flag-icons SVGs.
//! Run from rust/ after installing pulse's locked npm development dependencies.
//! rustc tools/assets.rs -C link-arg=-l:libgdk_pixbuf-2.0.so.0 -C link-arg=-l:libgobject-2.0.so.0 -o /tmp/dt-assets && /tmp/dt-assets
use std::{ffi::CString, fs, process::Command};
extern "C" {
    fn gdk_pixbuf_new_from_file_at_scale(
        path: *const i8,
        w: i32,
        h: i32,
        keep: i32,
        err: *mut usize,
    ) -> *mut u8;
    fn gdk_pixbuf_get_rowstride(p: *mut u8) -> i32;
    fn gdk_pixbuf_get_n_channels(p: *mut u8) -> i32;
    fn gdk_pixbuf_get_pixels(p: *mut u8) -> *const u8;
    fn g_object_unref(p: *mut u8);
}
fn render(path: &str, w: usize, h: usize) -> Vec<u8> {
    let name = CString::new(path).unwrap();
    let mut out = vec![];
    unsafe {
        let p = gdk_pixbuf_new_from_file_at_scale(
            name.as_ptr(),
            w as i32,
            h as i32,
            0,
            std::ptr::null_mut(),
        );
        assert!(!p.is_null(), "{}", path);
        let stride = gdk_pixbuf_get_rowstride(p) as usize;
        let n = gdk_pixbuf_get_n_channels(p) as usize;
        for y in 0..h {
            for x in 0..w {
                let px = gdk_pixbuf_get_pixels(p).add(y * stride + x * n);
                out.extend([
                    *px.add(2),
                    *px.add(1),
                    *px,
                    if n == 4 { *px.add(3) } else { 255 },
                ])
            }
        }
        g_object_unref(p);
    }
    out
}
fn main() {
    let base = "../pulse/node_modules/flag-icons";
    fs::create_dir_all("assets").unwrap();
    fs::copy(format!("{base}/LICENSE"), "assets/flag-icons-LICENSE.txt").unwrap();
    let mut flags = Vec::new();
    for a in b'a'..=b'z' {
        for b in b'a'..=b'z' {
            let code = format!("{}{}", a as char, b as char);
            let path = format!("{base}/flags/4x3/{code}.svg");
            if std::path::Path::new(&path).is_file() {
                flags.extend([a - 32, b - 32]);
                flags.extend(render(&path, 40, 30));
            }
        }
    }
    fs::write("assets/flags.bgra", flags).unwrap();
    let mut icons = Vec::new();
    for name in [
        "digithrone-mark",
        "motion/sun",
        "motion/moon",
        "motion/settings",
        "motion/route",
        "motion/server",
        "motion/refresh",
        "motion/testing",
        "motion/pin",
        "wireguard-icon",
        "motion/folder",
        "motion/play",
        "motion/stop",
        "motion/globe",
    ] {
        icons.extend(render(&format!("../res/branding/{name}.png"), 48, 48))
    }
    fs::write("assets/marks.bgra", icons).unwrap();
    let result=Command::new("node").args(["-e",r#"const p=require('../pulse/earth.json')[0],f=new Intl.DisplayNames('fa',{type:'region'}),e=new Intl.DisplayNames('en',{type:'region'});console.log(JSON.stringify(Object.fromEntries(Object.keys(p).map(k=>[k,[f.of(k),e.of(k)]]))))"#]).output().unwrap();
    assert!(result.status.success());
    fs::write("assets/names.json", result.stdout).unwrap();
}
