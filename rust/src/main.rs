#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
fn main() {
    desktop::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("DigiThrone desktop requires Windows. Use cargo test for the portable core.")
}
