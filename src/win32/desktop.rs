//! Enumerates monitors and windows, and applies placements.

use crate::command::{Command, CommandError};
use crate::filter::{WindowTraits, is_movable};
use crate::geometry::Rect;
use crate::model::{Monitor, Placement, ShowState, Snapshot, Window, WindowId};
use crate::numbering::sort_by_display_number;
use crate::planner::plan;
use windows::Win32::Foundation::{E_ACCESSDENIED, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Error, Result};

/// A window that could not be moved.
#[derive(Debug)]
pub struct Failure {
    pub title: String,
    pub message: String,
}

/// Outcome of a command.
#[derive(Debug)]
pub struct Report {
    pub moved: usize,
    pub failures: Vec<Failure>,
}

#[derive(Debug)]
pub enum RunError {
    Command(CommandError),
    Windows(Error),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Command(e) => e.fmt(f),
            Self::Windows(e) => write!(f, "cannot read window information: {e}"),
        }
    }
}

impl From<CommandError> for RunError {
    fn from(e: CommandError) -> Self {
        Self::Command(e)
    }
}

impl From<Error> for RunError {
    fn from(e: Error) -> Self {
        Self::Windows(e)
    }
}

/// Makes all coordinates physical pixels. Call once, right after the process starts.
pub fn enable_dpi_awareness() {
    // This only fails if awareness is already set, e.g. by a manifest, so ignore the result.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// Runs `command` against the current state of the desktop.
pub fn run(command: Command) -> std::result::Result<Report, RunError> {
    Ok(execute(&snapshot()?, command)?)
}

/// Runs `command` on the windows contained in `snapshot`.
pub fn execute(snapshot: &Snapshot, command: Command) -> std::result::Result<Report, CommandError> {
    let placements = plan(snapshot, command)?;
    let failures = apply(&placements, snapshot);
    Ok(Report { moved: placements.len() - failures.len(), failures })
}

pub fn monitors() -> Result<Vec<Monitor>> {
    Ok(enumerate_monitors()?.into_iter().map(|(_, m)| m).collect())
}

/// Lists the windows that can be moved, topmost first.
pub fn snapshot() -> Result<Snapshot> {
    unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(hwnd) };
        true.into()
    }
    let monitors = enumerate_monitors()?;
    let mut handles: Vec<HWND> = Vec::new();
    unsafe { EnumWindows(Some(collect), LPARAM(&raw mut handles as isize))? };
    let windows = handles.into_iter().filter_map(|h| inspect(h, &monitors)).collect();
    Ok(Snapshot { monitors: monitors.into_iter().map(|(_, m)| m).collect(), windows })
}

/// Applies placements without changing the active window or the stacking order.
///
/// Requests are posted without waiting for completion, so hung apps cannot block us.
fn apply(placements: &[Placement], snapshot: &Snapshot) -> Vec<Failure> {
    placements
        .iter()
        .filter_map(|p| {
            let target = snapshot.monitors.iter().find(|m| m.number == p.target)?;
            let error = apply_one(p, target).err()?;
            let title = snapshot.windows.iter().find(|w| w.id == p.window)?.title.clone();
            let message = if error.code() == E_ACCESSDENIED {
                "access denied (the app is running as administrator)".to_owned()
            } else {
                error.message()
            };
            Some(Failure { title, message })
        })
        .collect()
}

fn apply_one(p: &Placement, target: &Monitor) -> Result<()> {
    let hwnd = HWND(p.window.0 as _);
    match p.state {
        ShowState::Normal => set_rect(hwnd, p),
        ShowState::Maximized => {
            // Move without restoring, then point the restored position at the target as well.
            // The window is already maximized, so SW_SHOWMAXIMIZED only updates that position.
            // SW_SHOWNA would bring the window to the top of the stacking order.
            set_rect(hwnd, p)?;
            set_normal_rect(hwnd, p.normal_rect, target, SW_SHOWMAXIMIZED, WINDOWPLACEMENT_FLAGS(0))
        }
        ShowState::Minimized { restore_to_maximized } => {
            let flags = if restore_to_maximized {
                WPF_RESTORETOMAXIMIZED
            } else {
                WINDOWPLACEMENT_FLAGS(0)
            };
            set_normal_rect(hwnd, p.normal_rect, target, SW_SHOWMINNOACTIVE, flags)
        }
    }
}

fn set_rect(hwnd: HWND, p: &Placement) -> Result<()> {
    let r = p.rect;
    let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
    let set = || unsafe { SetWindowPos(hwnd, None, r.left, r.top, r.width(), r.height(), flags) };
    set()?;
    if p.dpi_changes {
        // Apps resize themselves on WM_DPICHANGED when entering a monitor with another DPI.
        // Set the rectangle again afterwards to get the intended size.
        set()?;
    }
    Ok(())
}

fn set_normal_rect(
    hwnd: HWND,
    rect: Rect,
    target: &Monitor,
    show: SHOW_WINDOW_CMD,
    flags: WINDOWPLACEMENT_FLAGS,
) -> Result<()> {
    let (dx, dy) = workspace_offset(target);
    let r = rect.offset(-dx, -dy);
    let placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        flags: flags | WPF_ASYNCWINDOWPLACEMENT,
        showCmd: show.0 as _,
        rcNormalPosition: RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom },
        ..Default::default()
    };
    unsafe { SetWindowPlacement(hwnd, &placement) }
}

/// `WINDOWPLACEMENT` is relative to the work area; this is its offset from screen coordinates.
fn workspace_offset(m: &Monitor) -> (i32, i32) {
    (m.work.left - m.bounds.left, m.work.top - m.bounds.top)
}

fn enumerate_monitors() -> Result<Vec<(HMONITOR, Monitor)>> {
    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        list: LPARAM,
    ) -> BOOL {
        unsafe { (*(list.0 as *mut Vec<HMONITOR>)).push(monitor) };
        true.into()
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    unsafe {
        EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut handles as isize)).ok()?;
    }
    let mut monitors = Vec::new();
    for handle in handles {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let (mut dpi, mut dpi_y) = (96, 96);
        unsafe {
            // Skip monitors that were unplugged since they were enumerated.
            if !GetMonitorInfoW(handle, (&raw mut info).cast()).as_bool() {
                continue;
            }
            let _ = GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        }
        let monitor = Monitor {
            number: 0,
            device: from_wide(&info.szDevice),
            bounds: from_win(info.monitorInfo.rcMonitor),
            work: from_win(info.monitorInfo.rcWork),
            dpi,
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        };
        monitors.push((handle, monitor));
    }
    sort_by_display_number(&mut monitors, |(_, m)| &m.device);
    for ((_, monitor), number) in monitors.iter_mut().zip(1..) {
        monitor.number = number;
    }
    Ok(monitors)
}

/// Collects information about a window, or `None` if it should not be moved.
fn inspect(hwnd: HWND, monitors: &[(HMONITOR, Monitor)]) -> Option<Window> {
    unsafe {
        // Most top-level windows are hidden, so rule them out first.
        if !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect).ok()?;
        let rect = from_win(rect);
        let style = WINDOW_STYLE(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32);
        let ex_style = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        let minimized = IsIconic(hwnd).as_bool();
        let mut class = [0; 256];
        let class_len = GetClassNameW(hwnd, &mut class).max(0) as usize;

        let traits = WindowTraits {
            class: String::from_utf16_lossy(&class[..class_len]),
            visible: true,
            cloaked: dwm_attribute::<u32>(hwnd, DWMWA_CLOAKED).is_some_and(|c| c != 0),
            minimized,
            empty: rect.width() <= 0 || rect.height() <= 0,
            owned: GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid()),
            has_caption: style.contains(WS_CAPTION),
            tool_window: ex_style.contains(WS_EX_TOOLWINDOW),
            app_window: ex_style.contains(WS_EX_APPWINDOW),
            no_activate: ex_style.contains(WS_EX_NOACTIVATE),
        };
        if !is_movable(&traits) {
            return None;
        }

        // For minimized windows this returns the monitor they were on before.
        let handle = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let (_, monitor) = monitors.iter().find(|(h, _)| *h == handle)?;

        let mut placement =
            WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(hwnd, &mut placement).ok()?;
        let (dx, dy) = workspace_offset(monitor);

        let state = if minimized {
            ShowState::Minimized {
                restore_to_maximized: placement.flags.contains(WPF_RESTORETOMAXIMIZED),
            }
        } else if IsZoomed(hwnd).as_bool() {
            ShowState::Maximized
        } else {
            ShowState::Normal
        };

        let mut title = [0; 512];
        let title_len = GetWindowTextW(hwnd, &mut title).max(0) as usize;
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));

        Some(Window {
            id: WindowId(hwnd.0 as isize),
            pid,
            title: String::from_utf16_lossy(&title[..title_len]),
            monitor: monitor.number,
            state,
            rect,
            frame: dwm_attribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS).map_or(rect, from_win),
            normal_rect: from_win(placement.rcNormalPosition).offset(dx, dy),
            resizable: style.contains(WS_THICKFRAME),
        })
    }
}

fn dwm_attribute<T: Default>(hwnd: HWND, attribute: DWMWINDOWATTRIBUTE) -> Option<T> {
    let mut value = T::default();
    let size = size_of::<T>() as u32;
    unsafe { DwmGetWindowAttribute(hwnd, attribute, (&raw mut value).cast(), size) }.ok()?;
    Some(value)
}

fn from_win(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

fn from_wide(s: &[u16]) -> String {
    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..end])
}
