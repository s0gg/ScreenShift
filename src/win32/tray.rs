//! The tray application.

use super::desktop;
use super::overlay::{Label, Overlays};
use crate::chord::{self, Kind, Pending, Step};
use crate::command::Command;
use crate::config::{Config, TEMPLATE};
use crate::hotkey::{Hotkey, Modifiers};
use crate::icon;
use crate::menu::{self, Action, Item};
use crate::model::{Monitor, MonitorNumber};
use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

/// Class name of the hidden window that receives messages.
///
/// The installer closes a running instance through it and waits for `MUTEX` to disappear, so keep
/// both in sync with `installer/screenshift.iss`.
pub const WINDOW_CLASS: PCWSTR = w!("ScreenShiftTray");
/// Held while the app is running, to allow only one instance.
const MUTEX: PCWSTR = w!("ScreenShiftTray.SingleInstance");
/// Notifies about interaction with the tray icon.
const WM_TRAY: u32 = WM_APP + 1;
/// Tells the running instance that a second one was started.
const WM_ALREADY_RUNNING: u32 = WM_APP + 2;
/// The tray icon was selected with the keyboard (not defined by the `windows` crate).
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

/// IDs of the leader hotkeys.
pub const HOTKEY_MOVE: i32 = 1;
pub const HOTKEY_SWAP: i32 = 2;
/// First ID for the number keys and Esc, which are registered only while waiting for input.
const HOTKEY_INPUT: i32 = 10;

/// Timer that hides the prompts.
const TIMER_OVERLAY: usize = 1;
const INPUT_TIMEOUT_MS: u32 = 10_000;
const NUMBERS_TIMEOUT_MS: u32 = 3_000;

const ICON_ID: u32 = 1;

thread_local! {
    static APP: OnceCell<&'static App> = const { OnceCell::new() };
}

/// Other messages can arrive in the middle of a Windows API call, so state lives in
/// separate cells that are never kept borrowed across such calls.
struct App {
    hwnd: HWND,
    icon: HICON,
    /// Message sent when Explorer restarts.
    taskbar_created: u32,
    config: RefCell<Config>,
    monitors: RefCell<Vec<Monitor>>,
    pending: Cell<Option<Pending>>,
    input_keys: Cell<i32>,
    overlays: RefCell<Option<Overlays>>,
}

pub fn main() -> Result<()> {
    desktop::enable_dpi_awareness();
    unsafe {
        // Held until the process exits.
        let _mutex = CreateMutexW(None, false, MUTEX)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(running) = FindWindowW(WINDOW_CLASS, None) {
                let _ = PostMessageW(Some(running), WM_ALREADY_RUNNING, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }

        let app = App::create()?;
        APP.with(|cell| cell.set(app).ok());
        app.add_icon();
        app.load_config(false);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let app = APP.with(|cell| cell.get().copied());
    match app {
        Some(app) if app.handle(msg, w, l) => LRESULT(0),
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

impl App {
    fn create() -> Result<&'static Self> {
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                lpszClassName: WINDOW_CLASS,
                ..Default::default()
            };
            RegisterClassW(&class);
            // Message-only windows do not receive TaskbarCreated, so use an ordinary hidden window.
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                WINDOW_CLASS,
                w!("ScreenShift"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            Ok(Box::leak(Box::new(Self {
                hwnd,
                icon: create_icon()?,
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
                config: RefCell::default(),
                monitors: RefCell::default(),
                pending: Cell::default(),
                input_keys: Cell::default(),
                overlays: RefCell::default(),
            })))
        }
    }

    /// Returns `true` if the message was handled.
    fn handle(&self, msg: u32, w: WPARAM, l: LPARAM) -> bool {
        match msg {
            WM_HOTKEY => match w.0 as i32 {
                HOTKEY_MOVE => self.start(Kind::Move),
                HOTKEY_SWAP => self.start(Kind::Swap),
                _ => self.input((l.0 >> 16) as u16),
            },
            WM_TIMER if w.0 == TIMER_OVERLAY => self.finish(),
            // Numbers may change along with the monitor layout, so abort any input.
            WM_DISPLAYCHANGE => self.finish(),
            WM_TRAY => match l.0 as u32 & 0xFFFF {
                WM_CONTEXTMENU | NIN_SELECT | NIN_KEYSELECT => {
                    let (x, y) = (w.0 as u16 as i16, (w.0 >> 16) as u16 as i16);
                    self.show_menu(x.into(), y.into());
                }
                _ => {}
            },
            WM_ALREADY_RUNNING => self.notify("ScreenShift is already running", ""),
            WM_DESTROY => {
                self.finish();
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &self.icon_data());
                    PostQuitMessage(0);
                }
            }
            _ if msg == self.taskbar_created => self.add_icon(),
            _ => return false,
        }
        true
    }

    // --- Number input ---

    fn start(&self, kind: Kind) {
        let Some(numbers) = self.refresh_monitors() else { return };
        if numbers.len() < 2 {
            self.notify(
                "Only one monitor is connected",
                "There is no other monitor to move windows to.",
            );
        }
        self.advance(chord::start(kind, self.pending.get(), &numbers));
    }

    fn input(&self, vk: u16) {
        let Some(pending) = self.pending.get() else { return };
        if vk == VK_ESCAPE.0 {
            self.finish();
        } else if let Some(number) = chord::digit_from_key(vk) {
            let numbers: Vec<_> = self.monitors.borrow().iter().map(|m| m.number).collect();
            self.advance(chord::digit(pending, number, &numbers));
        }
    }

    fn advance(&self, step: Step) {
        match step {
            Step::Wait(pending) => {
                if self.pending.replace(Some(pending)).is_none() {
                    self.grab_input_keys(pending.kind);
                }
                self.show_overlays(INPUT_TIMEOUT_MS, |n| Label {
                    caption: chord::caption(pending, n),
                    highlighted: pending.first == Some(n),
                });
            }
            Step::Execute(command) => {
                self.finish();
                self.run(command);
            }
            Step::Cancel => self.finish(),
        }
    }

    /// Stops waiting for input and hides the prompts.
    fn finish(&self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_OVERLAY) };
        self.pending.set(None);
        for id in HOTKEY_INPUT..HOTKEY_INPUT + self.input_keys.take() {
            let _ = unsafe { UnregisterHotKey(Some(self.hwnd), id) };
        }
        let overlays = self.overlays.take();
        drop(overlays);
    }

    /// Borrows the number keys and Esc while waiting for input.
    fn grab_input_keys(&self, kind: Kind) {
        let leader = {
            let hotkeys = &self.config.borrow().hotkeys;
            match kind {
                Kind::Move => hotkeys.move_all.modifiers,
                Kind::Swap => hotkeys.swap.modifiers,
            }
        };
        let top_row = VK_1.0..=VK_9.0;
        let numpad = VK_NUMPAD1.0..=VK_NUMPAD9.0;
        let plain = top_row.clone().chain(numpad).chain([VK_ESCAPE.0]);
        // Accept numbers even while the modifiers of the leader are still held down.
        let keys = plain
            .map(|key| Hotkey { modifiers: Modifiers::NONE, key })
            .chain(top_row.map(|key| Hotkey { modifiers: leader, key }));
        let mut count = 0;
        for hotkey in keys {
            // If another app owns some of these keys, the remaining ones still work.
            let _ = self.register(HOTKEY_INPUT + count, hotkey);
            count += 1;
        }
        self.input_keys.set(count);
    }

    fn register(&self, id: i32, hotkey: Hotkey) -> Result<()> {
        // Ignore auto-repeat so that holding the key does not trigger it again and again.
        let modifiers = HOT_KEY_MODIFIERS(hotkey.modifiers.0) | MOD_NOREPEAT;
        unsafe { RegisterHotKey(Some(self.hwnd), id, modifiers, hotkey.key.into()) }
    }

    fn show_overlays(&self, timeout_ms: u32, label: impl Fn(MonitorNumber) -> Label) {
        let overlays = match self.overlays.take() {
            Some(overlays) => {
                overlays.update(&label);
                Some(overlays)
            }
            None => {
                let monitors = self.monitors.borrow().clone();
                // Typing numbers works even if the prompts cannot be shown.
                Overlays::show(&monitors, &label).ok()
            }
        };
        self.overlays.replace(overlays);
        unsafe { SetTimer(Some(self.hwnd), TIMER_OVERLAY, timeout_ms, None) };
    }

    // --- Actions ---

    fn run(&self, command: Command) {
        match desktop::run(command) {
            Ok(report) if report.failures.is_empty() => {}
            Ok(report) => {
                let details: Vec<_> =
                    report.failures.iter().map(|f| format!("{}: {}", f.title, f.message)).collect();
                self.notify(
                    &format!("Could not move {} window(s)", report.failures.len()),
                    &details.join("\n"),
                );
            }
            Err(e) => self.notify("The command failed", &e.to_string()),
        }
    }

    fn show_menu(&self, x: i32, y: i32) {
        self.finish();
        if self.refresh_monitors().is_none() {
            return;
        }
        let items = menu::build(&self.monitors.borrow());
        let mut actions = Vec::new();
        let Ok(popup) = build_popup(&items, &mut actions) else { return };
        let selected = unsafe {
            // Otherwise clicking outside the menu would not close it.
            let _ = SetForegroundWindow(self.hwnd);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
            let id = TrackPopupMenu(popup, flags, x, y, None, self.hwnd, None).0;
            let _ = DestroyMenu(popup);
            id as usize
        };
        // 0 means that nothing was selected.
        let Some(action) = selected.checked_sub(1).and_then(|i| actions.get(i).copied()) else {
            return;
        };
        match action {
            Action::Run(command) => self.run(command),
            Action::ShowNumbers => self.show_overlays(NUMBERS_TIMEOUT_MS, |_| Label {
                caption: "Monitor number",
                highlighted: false,
            }),
            Action::OpenConfig => {
                if let Err(e) = open_config() {
                    self.notify("Could not open the settings file", &e);
                }
            }
            Action::ReloadConfig => self.load_config(true),
            Action::Quit => {
                let _ = unsafe { DestroyWindow(self.hwnd) };
            }
        }
    }

    /// Loads and applies the settings, keeping the current ones (initially the defaults) on error.
    fn load_config(&self, announce: bool) {
        self.finish();
        match read_config() {
            Ok(config) => {
                self.config.replace(config);
                if announce {
                    self.notify("Settings reloaded", "");
                }
            }
            Err(e) => self.notify("Could not read the settings file", &e),
        }
        let hotkeys = self.config.borrow().hotkeys.clone();
        for (id, hotkey) in [(HOTKEY_MOVE, hotkeys.move_all), (HOTKEY_SWAP, hotkeys.swap)] {
            let _ = unsafe { UnregisterHotKey(Some(self.hwnd), id) };
            if self.register(id, hotkey).is_err() {
                self.notify(
                    &format!("Could not register the hotkey {hotkey}"),
                    "Another app is using it. Choose a different one in the settings file.",
                );
            }
        }
    }

    fn refresh_monitors(&self) -> Option<Vec<MonitorNumber>> {
        match desktop::monitors() {
            Ok(monitors) => {
                let numbers = monitors.iter().map(|m| m.number).collect();
                self.monitors.replace(monitors);
                Some(numbers)
            }
            Err(e) => {
                self.notify("Could not read monitor information", &e.message());
                None
            }
        }
    }

    // --- Tray icon ---

    fn icon_data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: ICON_ID,
            ..Default::default()
        }
    }

    fn add_icon(&self) {
        let mut data = self.icon_data();
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = self.icon;
        copy_wide(&mut data.szTip, &format!("ScreenShift {}", crate::VERSION));
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &data);
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
    }

    fn notify(&self, title: &str, text: &str) {
        let mut data = self.icon_data();
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_NONE;
        copy_wide(&mut data.szInfoTitle, title);
        // A notification with an empty body would not be shown at all.
        copy_wide(&mut data.szInfo, if text.is_empty() { " " } else { text });
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }
}

/// Builds the menu. The ID of an item is its position in `actions` plus 1.
fn build_popup(items: &[Item], actions: &mut Vec<Action>) -> Result<HMENU> {
    unsafe {
        let popup = CreatePopupMenu()?;
        for item in items {
            match item {
                Item::Separator => AppendMenuW(popup, MF_SEPARATOR, 0, None)?,
                Item::Action { label, action } => {
                    actions.push(*action);
                    AppendMenuW(popup, MF_STRING, actions.len(), &HSTRING::from(label))?;
                }
                Item::Submenu { label, items } => {
                    let child = build_popup(items, actions)?;
                    AppendMenuW(popup, MF_POPUP, child.0 as usize, &HSTRING::from(label))?;
                }
            }
        }
        Ok(popup)
    }
}

fn create_icon() -> Result<HICON> {
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let image = icon::bgra(size as u32);
    // Transparency comes from alpha, so the mask stays empty. Its rows are 2-byte aligned.
    let mask = vec![0u8; ((size + 15) / 16 * 2 * size) as usize];
    unsafe { CreateIcon(None, size, size, 1, 32, mask.as_ptr(), image.as_ptr()) }
}

fn config_path() -> std::result::Result<PathBuf, String> {
    let appdata =
        std::env::var_os("APPDATA").ok_or("the APPDATA environment variable is not set")?;
    Ok(PathBuf::from(appdata).join("ScreenShift").join("config.toml"))
}

fn read_config() -> std::result::Result<Config, String> {
    match std::fs::read_to_string(config_path()?) {
        Ok(text) => Config::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e.to_string()),
    }
}

/// Opens the settings file, creating it from the template if necessary.
fn open_config() -> std::result::Result<(), String> {
    let path = config_path()?;
    if !path.exists() {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, TEMPLATE).map_err(|e| e.to_string())?;
    }
    let file = HSTRING::from(path.as_os_str());
    // Return values up to 32 indicate failure.
    let opened = unsafe { ShellExecuteW(None, w!("open"), &file, None, None, SW_SHOWNORMAL) };
    if opened.0 as usize > 32 {
        return Ok(());
    }
    // Fall back to Notepad if no app is associated with .toml files.
    let quoted = HSTRING::from(format!("\"{}\"", path.display()));
    let opened =
        unsafe { ShellExecuteW(None, None, w!("notepad.exe"), &quoted, None, SW_SHOWNORMAL) };
    if opened.0 as usize > 32 { Ok(()) } else { Err(path.display().to_string()) }
}

/// Writes as much as fits while keeping the terminating NUL.
fn copy_wide<const N: usize>(buffer: &mut [u16; N], text: &str) {
    for (slot, unit) in buffer[..N - 1].iter_mut().zip(text.encode_utf16()) {
        *slot = unit;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;

    /// Reads a Win32 menu back as item labels and the actions they trigger.
    fn read_back(popup: HMENU, actions: &[Action]) -> Vec<(String, Option<Action>)> {
        let mut found = Vec::new();
        for i in 0..unsafe { GetMenuItemCount(Some(popup)) } {
            let mut text = [0; 128];
            let len = unsafe { GetMenuStringW(popup, i as u32, Some(&mut text), MF_BYPOSITION) };
            let label = String::from_utf16_lossy(&text[..len as usize]);
            let child = unsafe { GetSubMenu(popup, i) };
            if child.is_invalid() {
                let id = unsafe { GetMenuItemID(popup, i) } as usize;
                found.push((label, id.checked_sub(1).map(|i| actions[i])));
            } else {
                found.push((label, None));
                found.extend(read_back(child, actions));
            }
        }
        found
    }

    fn flatten(items: &[Item]) -> Vec<(String, Option<Action>)> {
        items
            .iter()
            .flat_map(|item| match item {
                Item::Separator => vec![(String::new(), None)],
                Item::Action { label, action } => vec![(label.clone(), Some(*action))],
                Item::Submenu { label, items } => {
                    let mut all = vec![(label.clone(), None)];
                    all.extend(flatten(items));
                    all
                }
            })
            .collect()
    }

    #[test]
    fn popup_items_trigger_the_action_they_are_labelled_with() {
        let monitors: Vec<_> = (1..=4)
            .map(|number| Monitor {
                number,
                device: String::new(),
                bounds: Rect::new(0, 0, 1920, 1080),
                work: Rect::new(0, 0, 1920, 1032),
                dpi: 96,
                primary: number == 1,
            })
            .collect();
        let items = menu::build(&monitors);
        let mut actions = Vec::new();
        let popup = build_popup(&items, &mut actions).unwrap();
        assert_eq!(read_back(popup, &actions), flatten(&items));
        unsafe { DestroyMenu(popup) }.unwrap();
    }

    #[test]
    fn long_notifications_are_truncated_and_terminated() {
        let mut buffer = [0xFFFF; 4];
        buffer[3] = 0;
        copy_wide(&mut buffer, "abcde");
        assert_eq!(String::from_utf16_lossy(&buffer), "abc\0");
    }
}
