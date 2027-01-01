use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets/desktop.rc");
    println!("cargo:rerun-if-changed=../res/branding/digithrone.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let res = out.join(if msvc { "desktop.res" } else { "desktop.o" });
    let mut cmd = if msvc {
        // Locate the SDK when Cargo is run outside a Developer Command Prompt.
        let kits = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
            .join("Windows Kits/10/bin");
        let rc = kits
            .read_dir()
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|d| d.path().join("x64/rc.exe"))
            .filter(|p| p.is_file())
            .max()
            .unwrap_or_else(|| "rc.exe".into());
        let mut cmd = Command::new(rc);
        cmd.args(["/nologo", "/fo"])
            .arg(&res)
            .arg("assets/desktop.rc");
        cmd
    } else {
        let mut cmd = Command::new(if cfg!(windows) {
            "windres"
        } else {
            "x86_64-w64-mingw32-windres"
        });
        cmd.args(["-O", "coff", "-i", "assets/desktop.rc", "-o"])
            .arg(&res);
        cmd
    };
    assert!(
        cmd.status()
            .expect("Install Windows SDK or MinGW resource tools")
            .success(),
        "Unable to embed DigiThrone resources"
    );
    println!("cargo:rustc-link-arg-bin=digithrone-rust={}", res.display());
}
