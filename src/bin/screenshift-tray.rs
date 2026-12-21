//! Tray version.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    screenshift::win32::tray::main()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("ScreenShift only runs on Windows");
    std::process::exit(1);
}
