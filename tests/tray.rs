//! Tests that start the real tray application.
//!
//! They stop short of actually moving or swapping, so open windows stay where they are.
//! Hotkeys are tested by posting `WM_HOTKEY` directly instead of sending key strokes.
#![cfg(windows)]

use screenshift::win32::{desktop, overlay, tray};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CTRL_ALT_SHIFT: HOT_KEY_MODIFIERS =
    HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_SHIFT.0);

/// Only one instance can run at a time, so run the tests one by one.
fn setup() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    desktop::enable_dpi_awareness();
    assert!(
        unsafe { FindWindowW(tray::WINDOW_CLASS, None) }.is_err(),
        "ScreenShift is already running; quit it before running the tests"
    );
    guard
}

fn wait_until(what: &str, ok: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !ok() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Whether the hotkey is registered, by any process.
fn is_taken(modifiers: HOT_KEY_MODIFIERS, key: u16) -> bool {
    unsafe {
        let free = RegisterHotKey(None, 1, modifiers, key.into()).is_ok();
        if free {
            UnregisterHotKey(None, 1).unwrap();
        }
        !free
    }
}

struct Tray {
    child: Child,
    hwnd: HWND,
    appdata: PathBuf,
}

impl Tray {
    fn command(appdata: &PathBuf) -> Command {
        let test = std::env::current_exe().unwrap();
        let exe = test
            .ancestors()
            .map(|d| d.join("screenshift-tray.exe"))
            .find(|p| p.exists())
            .expect("screenshift-tray.exe was not found");
        let mut command = Command::new(exe);
        command.env("APPDATA", appdata);
        command
    }

    fn start(name: &str, config: Option<&str>) -> Self {
        let appdata =
            std::env::temp_dir().join(format!("screenshift-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(appdata.join("ScreenShift")).unwrap();
        if let Some(config) = config {
            std::fs::write(appdata.join("ScreenShift/config.toml"), config).unwrap();
        }
        let child = Self::command(&appdata).spawn().unwrap();
        let mut tray = Self { child, hwnd: HWND::default(), appdata };
        wait_until("the tray app to start", || {
            unsafe { FindWindowW(tray::WINDOW_CLASS, None) }.is_ok()
        });
        tray.hwnd = unsafe { FindWindowW(tray::WINDOW_CLASS, None) }.unwrap();
        tray
    }

    fn press(&self, id: i32, key: VIRTUAL_KEY) {
        let lparam = LPARAM(isize::from(key.0 as i16) << 16);
        unsafe { PostMessageW(Some(self.hwnd), WM_HOTKEY, WPARAM(id as usize), lparam) }.unwrap();
    }

    /// Whether the foreground window belongs to this process.
    ///
    /// Checks the owner rather than whether the foreground changed, which other apps may cause.
    fn has_focus(&self) -> bool {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
        pid == self.child.id()
    }

    fn quit(&mut self) -> ExitStatus {
        unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "the tray app did not exit");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.appdata);
    }
}

/// Captions of the prompts currently shown.
fn captions() -> Vec<String> {
    let mut found = Vec::new();
    let mut previous = None;
    while let Ok(hwnd) = unsafe { FindWindowExW(None, previous, overlay::WINDOW_CLASS, None) } {
        let mut text = [0; 64];
        let len = unsafe { GetWindowTextW(hwnd, &mut text) };
        found.push(String::from_utf16_lossy(&text[..len as usize]));
        previous = Some(hwnd);
    }
    found.sort();
    found
}

#[test]
fn leader_prompts_on_every_monitor_and_borrows_digits_until_cancelled() {
    let _guard = setup();
    let monitors = desktop::monitors().unwrap().len();
    if monitors < 3 {
        eprintln!("skipped: with fewer than three monitors a single number runs the command");
        return;
    }
    let one = b'1' as u16;
    assert!(!is_taken(MOD_NOREPEAT, one));

    let mut tray = Tray::start("prompt", None);
    wait_until("the leader hotkeys to be registered", || is_taken(CTRL_ALT_SHIFT, b'S' as u16));
    assert!(is_taken(CTRL_ALT_SHIFT, b'M' as u16));
    assert!(!is_taken(MOD_NOREPEAT, one), "number keys must stay free while idle");
    tray.press(tray::HOTKEY_MOVE, VK_M);
    wait_until("the source prompts", || captions() == vec!["Move from?"; monitors]);
    wait_until("the number keys to be borrowed", || is_taken(MOD_NOREPEAT, one));
    assert!(is_taken(MOD_NOREPEAT, VK_ESCAPE.0));

    tray.press(99, VK_1);
    let mut expected = vec!["Move here?"; monitors - 1];
    expected.push("Source");
    wait_until("the target prompts", || captions() == expected);
    assert!(!tray.has_focus(), "the prompts took focus");

    // Switch to swapping halfway through and pick with the numpad.
    tray.press(tray::HOTKEY_SWAP, VK_S);
    wait_until("the swap prompts", || captions() == vec!["Swap which?"; monitors]);
    tray.press(99, VK_NUMPAD2);
    wait_until("the swap partner prompts", || captions().contains(&"Swapping".to_owned()));

    tray.press(99, VK_ESCAPE);
    wait_until("the prompts to disappear", || captions().is_empty());
    wait_until("the number keys to be released", || !is_taken(MOD_NOREPEAT, one));
    assert!(!is_taken(MOD_NOREPEAT, VK_ESCAPE.0));
    assert!(!tray.has_focus(), "the app took focus after finishing");

    assert!(tray.quit().success());
    assert!(!is_taken(CTRL_ALT_SHIFT, b'M' as u16));
}

#[test]
fn configured_hotkeys_replace_the_defaults() {
    let _guard = setup();
    let _tray = Tray::start("config", Some("[hotkeys]\nmove = \"Ctrl+Alt+Shift+F20\"\n"));
    wait_until("the leader hotkeys to be registered", || is_taken(CTRL_ALT_SHIFT, b'S' as u16));
    assert!(is_taken(CTRL_ALT_SHIFT, VK_F20.0));
    assert!(!is_taken(CTRL_ALT_SHIFT, b'M' as u16));
}

#[test]
fn broken_config_falls_back_to_the_defaults() {
    let _guard = setup();
    let _tray = Tray::start("broken", Some("[hotkeys\n"));
    wait_until("the leader hotkeys to be registered", || is_taken(CTRL_ALT_SHIFT, b'S' as u16));
    assert!(is_taken(CTRL_ALT_SHIFT, b'M' as u16));
}

#[test]
fn second_instance_exits_and_leaves_the_first_running() {
    let _guard = setup();
    let mut tray = Tray::start("single", None);
    let mut second = Tray::command(&tray.appdata).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while second.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = second.kill();
            panic!("the second instance did not exit");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(tray.child.try_wait().unwrap().is_none());
}
