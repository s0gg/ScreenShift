//! Data types describing a snapshot of monitors and windows.

use crate::geometry::Rect;

/// Monitor number shown to the user (consecutive, starting at 1).
pub type MonitorNumber = u8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    pub number: MonitorNumber,
    pub device: String,
    /// The whole monitor, in physical pixels.
    pub bounds: Rect,
    /// The work area, which excludes the taskbar.
    pub work: Rect,
    pub dpi: u32,
    pub primary: bool,
}

/// Value of a window handle (HWND).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowId(pub isize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowState {
    Normal,
    Maximized,
    Minimized { restore_to_maximized: bool },
}

impl std::fmt::Display for ShowState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Normal => "normal",
            Self::Maximized => "maximized",
            Self::Minimized { .. } => "minimized",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub id: WindowId,
    pub pid: u32,
    pub title: String,
    pub monitor: MonitorNumber,
    pub state: ShowState,
    /// The window rectangle, including invisible resize borders.
    pub rect: Rect,
    /// The frame that is actually visible.
    pub frame: Rect,
    /// Where the window goes when restored, in screen coordinates.
    pub normal_rect: Rect,
    pub resizable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub monitors: Vec<Monitor>,
    pub windows: Vec<Window>,
}

/// Where a single window should go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub window: WindowId,
    pub target: MonitorNumber,
    pub state: ShowState,
    pub rect: Rect,
    pub normal_rect: Rect,
    /// Whether the DPI differs on the target, in which case the app's own resizing must be undone.
    pub dpi_changes: bool,
}
