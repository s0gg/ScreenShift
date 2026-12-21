//! Integration tests on the real desktop.
//!
//! The test binary runs itself as a child process and only touches windows created there.
//! Other open windows are left alone. At least two monitors are required.
#![cfg(windows)]

use screenshift::command::Command;
use screenshift::geometry::Rect;
use screenshift::model::{Monitor, ShowState, Snapshot, Window};
use screenshift::planner::plan;
use screenshift::win32::desktop;
use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::{Mutex, MutexGuard, Once};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

const HOST_ENV: &str = "SCREENSHIFT_TEST_HOST";
const READY: &str = "host-ready";

/// The tests share the screen, so run them one at a time.
fn setup() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    static INIT: Once = Once::new();
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    INIT.call_once(desktop::enable_dpi_awareness);
    guard
}

struct Host {
    child: Child,
}

impl Host {
    /// Creates windows from space-separated `kind:left:top:width:height` specs.
    /// Later ones are stacked on top of earlier ones.
    fn spawn(specs: &str) -> Self {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "host_process", "--ignored", "--nocapture"])
            .env(HOST_ENV, specs)
            .env("WSLENV", format!("{HOST_ENV}/w"))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        assert!(lines.any(|l| l.unwrap().contains(READY)), "the host did not start");
        let host = Self { child };
        host.wait_until("windows to appear", |s| {
            s.windows.len() == specs.split_whitespace().count()
        });
        host
    }

    /// A snapshot containing only the windows of this host.
    fn snapshot(&self) -> Snapshot {
        let mut s = desktop::snapshot().unwrap();
        s.windows.retain(|w| w.pid == self.child.id());
        s
    }

    fn window(&self, title: &str) -> Window {
        let s = self.snapshot();
        s.windows.into_iter().find(|w| w.title == title).unwrap_or_else(|| panic!("{title}"))
    }

    /// Whether the foreground window belongs to this host.
    fn has_focus(&self) -> bool {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
        pid == self.child.id()
    }

    fn run(&self, command: Command) {
        let report = desktop::execute(&self.snapshot(), command).unwrap();
        assert!(report.failures.is_empty(), "{report:?}");
    }

    fn wait_until(&self, what: &str, ok: impl Fn(&Snapshot) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let s = self.snapshot();
            if ok(&s) {
                return;
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}: {s:#?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_for_monitor(&self, title: &str, monitor: u8) -> Window {
        self.wait_until(&format!("{title} to move to monitor {monitor}"), |s| {
            s.windows.iter().any(|w| w.title == title && w.monitor == monitor)
        });
        self.window(title)
    }

    fn show(&self, title: &str, command: SHOW_WINDOW_CMD) {
        let hwnd = HWND(self.window(title).id.0 as _);
        let _ = unsafe { ShowWindow(hwnd, command) };
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The two monitors to use, or `None` if there is only one.
fn pair() -> Option<(Monitor, Monitor)> {
    let mut m = desktop::monitors().unwrap().into_iter();
    let pair = m.next().zip(m.next());
    if pair.is_none() {
        eprintln!("skipped: only one monitor is connected");
    }
    pair
}

fn spec(kind: &str, r: Rect) -> String {
    format!("{kind}:{}:{}:{}:{}", r.left, r.top, r.width(), r.height())
}

/// A 640x400 rectangle at (100, 80) within the work area of the monitor.
fn sample(m: &Monitor) -> Rect {
    let (x, y) = (m.work.left + 100, m.work.top + 80);
    Rect::new(x, y, x + 640, y + 400)
}

#[test]
fn monitors_are_numbered_consecutively() {
    let _guard = setup();
    let m = desktop::monitors().unwrap();
    assert!(!m.is_empty());
    assert!(m.iter().zip(1..).all(|(m, n)| m.number == n));
    assert_eq!(m.iter().filter(|m| m.primary).count(), 1);
    assert!(m.iter().all(|m| m.bounds.contains(&m.work) && m.dpi >= 96));
}

#[test]
fn normal_window_moves_without_taking_focus() {
    let _guard = setup();
    let Some((a, b)) = pair() else { return };
    let host = Host::spawn(&spec("normal", sample(&a)));
    let had_focus = host.has_focus();

    let s = host.snapshot();
    let expected = plan(&s, Command::Move { from: 1, to: 2 }).unwrap()[0].rect;
    host.run(Command::Move { from: 1, to: 2 });

    let w = host.wait_for_monitor("normal", 2);
    assert_eq!(w.state, ShowState::Normal);
    assert_eq!(w.rect, expected);
    assert!(b.work.contains(&w.frame));
    assert!(had_focus || !host.has_focus(), "the moved window took focus");
}

#[test]
fn maximized_window_stays_maximized_and_restores_on_the_target() {
    let _guard = setup();
    let Some((a, b)) = pair() else { return };
    let host = Host::spawn(&spec("maximized", sample(&a)));
    let had_focus = host.has_focus();

    host.run(Command::Move { from: 1, to: 2 });
    let w = host.wait_for_monitor("maximized", 2);
    assert_eq!(w.state, ShowState::Maximized);
    assert_eq!(w.frame, b.work);
    assert!(had_focus || !host.has_focus(), "the moved window took focus");

    host.wait_until("the restored position to update", |s| {
        b.work.contains(&s.windows[0].normal_rect)
    });
    host.show("maximized", SW_SHOWNOACTIVATE);
    host.wait_until("the window to be restored", |s| s.windows[0].state == ShowState::Normal);
    assert_eq!(host.window("maximized").monitor, 2);
}

#[test]
fn minimized_window_stays_minimized_and_restores_on_the_target() {
    let _guard = setup();
    let Some((a, _)) = pair() else { return };
    let host = Host::spawn(&spec("minimized", sample(&a)));
    assert_eq!(host.window("minimized").monitor, 1);

    host.run(Command::Move { from: 1, to: 2 });
    let w = host.wait_for_monitor("minimized", 2);
    assert_eq!(w.state, ShowState::Minimized { restore_to_maximized: false });

    host.show("minimized", SW_SHOWNOACTIVATE);
    host.wait_until("the window to be restored", |s| s.windows[0].state == ShowState::Normal);
    assert_eq!(host.window("minimized").monitor, 2);
}

#[test]
fn window_minimized_from_maximized_remembers_to_maximize_on_the_target() {
    let _guard = setup();
    let Some((a, b)) = pair() else { return };
    let host = Host::spawn(&spec("maxmin", sample(&a)));

    host.run(Command::Move { from: 1, to: 2 });
    let w = host.wait_for_monitor("maxmin", 2);
    assert_eq!(w.state, ShowState::Minimized { restore_to_maximized: true });

    host.show("maxmin", SW_RESTORE);
    host.wait_until("the window to be maximized again", |s| {
        s.windows[0].state == ShowState::Maximized
    });
    assert_eq!(host.window("maxmin").frame, b.work);
}

#[test]
fn fullscreen_window_covers_the_target_monitor() {
    let _guard = setup();
    let Some((a, b)) = pair() else { return };
    let host = Host::spawn(&spec("popup", a.bounds));
    host.run(Command::Move { from: 1, to: 2 });
    assert_eq!(host.wait_for_monitor("popup", 2).rect, b.bounds);
}

#[test]
fn swap_exchanges_windows_and_keeps_the_stacking_order() {
    let _guard = setup();
    let Some((a, b)) = pair() else { return };
    let host = Host::spawn(&format!(
        "{} {} {}",
        spec("maximized", sample(&a)),
        spec("normal", sample(&a)),
        spec("fixed", sample(&b)),
    ));
    let titles = |s: &Snapshot| s.windows.iter().map(|w| w.title.clone()).collect::<Vec<_>>();
    let before = host.snapshot();

    host.run(Command::Swap { a: 1, b: 2 });
    host.wait_for_monitor("maximized", 2);
    host.wait_for_monitor("normal", 2);
    let fixed = host.wait_for_monitor("fixed", 1);
    assert_eq!((fixed.rect.width(), fixed.rect.height()), (640, 400));
    assert_eq!(titles(&host.snapshot()), titles(&before));

    host.run(Command::Swap { a: 1, b: 2 });
    host.wait_for_monitor("fixed", 2);
    host.wait_for_monitor("normal", 1);
    host.wait_for_monitor("maximized", 1);
    host.wait_until("the original layout to return", |s| s.windows == before.windows);
}

#[test]
fn windows_closed_in_the_meantime_are_reported_as_failures() {
    let _guard = setup();
    let Some((a, _)) = pair() else { return };
    let host = Host::spawn(&spec("normal", sample(&a)));
    let stale = host.snapshot();
    drop(host);

    let report = desktop::execute(&stale, Command::Move { from: 1, to: 2 }).unwrap();
    assert_eq!(report.moved, 0);
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].title, "normal");
}

/// The child process owning the test windows, started by `Host::spawn`.
#[test]
#[ignore = "started as a child process by Host::spawn"]
fn host_process() {
    let Ok(specs) = std::env::var(HOST_ENV) else { return };
    desktop::enable_dpi_awareness();

    unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    unsafe {
        let instance = GetModuleHandleW(None).unwrap();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: w!("ScreenShiftTest"),
            ..Default::default()
        };
        RegisterClassW(&class);
        for spec in specs.split_whitespace() {
            let mut parts = spec.split(':');
            let kind = parts.next().unwrap();
            let n: Vec<i32> = parts.map(|p| p.parse().unwrap()).collect();
            let style = match kind {
                "fixed" => WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
                "popup" => WS_POPUP,
                _ => WS_OVERLAPPEDWINDOW,
            };
            let title = windows::core::HSTRING::from(kind);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("ScreenShiftTest"),
                &title,
                style,
                n[0],
                n[1],
                n[2],
                n[3],
                None,
                None,
                Some(instance.into()),
                None,
            )
            .unwrap();
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            if matches!(kind, "maximized" | "maxmin") {
                let _ = ShowWindow(hwnd, SW_MAXIMIZE);
            }
            if matches!(kind, "minimized" | "maxmin") {
                let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
            }
        }
        println!("\n{READY}");
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}
