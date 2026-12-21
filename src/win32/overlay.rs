//! Shows a number and a prompt in the center of each monitor.

use crate::model::{Monitor, MonitorNumber};
use std::sync::Once;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

pub const WINDOW_CLASS: PCWSTR = w!("ScreenShiftOverlay");

/// Size at 96 DPI.
const WIDTH: i32 = 340;
const HEIGHT: i32 = 280;
const OPACITY: u8 = 235;
const BACKGROUND: COLORREF = COLORREF(0x0024_2020);
const HIGHLIGHT: COLORREF = COLORREF(0x00EB_6325);
const TEXT: COLORREF = COLORREF(0x00FF_FFFF);

/// What to display.
pub struct Label {
    pub caption: &'static str,
    pub highlighted: bool,
}

/// Prompts on all monitors, which disappear when dropped.
///
/// They never take focus, and mouse input passes through to the windows behind.
pub struct Overlays {
    windows: Vec<(HWND, MonitorNumber)>,
}

impl Overlays {
    pub fn show(monitors: &[Monitor], label: impl Fn(MonitorNumber) -> Label) -> Result<Self> {
        register_class()?;
        let mut overlays = Self { windows: Vec::new() };
        for m in monitors {
            overlays.windows.push((create(m)?, m.number));
        }
        overlays.update(label);
        for &(hwnd, _) in &overlays.windows {
            let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        }
        Ok(overlays)
    }

    pub fn update(&self, label: impl Fn(MonitorNumber) -> Label) {
        for &(hwnd, number) in &self.windows {
            let label = label(number);
            unsafe {
                // The title holds the caption, the user data the number and the highlight flag.
                let _ = SetWindowTextW(hwnd, &HSTRING::from(label.caption));
                let data = isize::from(number) | isize::from(label.highlighted) << 8;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, data);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
    }
}

impl Drop for Overlays {
    fn drop(&mut self) {
        for &(hwnd, _) in &self.windows {
            let _ = unsafe { DestroyWindow(hwnd) };
        }
    }
}

fn register_class() -> Result<()> {
    static ONCE: Once = Once::new();
    let instance = unsafe { GetModuleHandleW(None)? };
    ONCE.call_once(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: WINDOW_CLASS,
            ..Default::default()
        };
        unsafe { RegisterClassW(&class) };
    });
    Ok(())
}

fn create(m: &Monitor) -> Result<HWND> {
    let scale = |v: i32| v * m.dpi as i32 / 96;
    let (width, height) = (scale(WIDTH), scale(HEIGHT));
    let left = m.work.left + (m.work.width() - width) / 2;
    let top = m.work.top + (m.work.height() - height) / 2;
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            WINDOW_CLASS,
            None,
            WS_POPUP,
            left,
            top,
            width,
            height,
            None,
            None,
            Some(GetModuleHandleW(None)?.into()),
            None,
        )?;
        SetLayeredWindowAttributes(hwnd, COLORREF(0), OPACITY, LWA_ALPHA)?;
        // Not supported on Windows 10, where the corners simply stay square.
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner).cast(),
            size_of_val(&corner) as u32,
        );
        Ok(hwnd)
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

fn paint(hwnd: HWND) {
    unsafe {
        let data = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        let (number, highlighted) = (data & 0xFF, data >> 8 != 0);
        let mut caption = [0; 64];
        let caption_len = GetWindowTextW(hwnd, &mut caption).max(0) as usize;
        let mut number: Vec<u16> = number.to_string().encode_utf16().collect();

        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut area = RECT::default();
        let _ = GetClientRect(hwnd, &mut area);
        let brush = CreateSolidBrush(if highlighted { HIGHLIGHT } else { BACKGROUND });
        FillRect(hdc, &area, brush);
        let _ = DeleteObject(brush.into());

        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, TEXT);
        let scale = |v: i32| v * GetDpiForWindow(hwnd) as i32 / 96;
        let split = area.bottom - scale(80);
        draw(hdc, &mut number, RECT { bottom: split, ..area }, scale(170));
        let below = RECT { top: split, bottom: area.bottom - scale(20), ..area };
        draw(hdc, &mut caption[..caption_len], below, scale(32));
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe fn draw(hdc: HDC, text: &mut [u16], mut area: RECT, height: i32) {
    unsafe {
        let font = CreateFontW(
            -height,
            0,
            0,
            0,
            FW_SEMIBOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let previous = SelectObject(hdc, font.into());
        DrawTextW(hdc, text, &mut area, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(hdc, previous);
        let _ = DeleteObject(font.into());
    }
}
