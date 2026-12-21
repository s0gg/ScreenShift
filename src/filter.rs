//! Decides which windows are subject to moving.

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowTraits {
    pub class: String,
    pub visible: bool,
    /// Hidden by DWM (on another virtual desktop, a suspended Store app, and so on).
    pub cloaked: bool,
    pub minimized: bool,
    /// Zero width or height.
    pub empty: bool,
    pub owned: bool,
    pub has_caption: bool,
    pub tool_window: bool,
    pub app_window: bool,
    pub no_activate: bool,
}

/// Window classes of the shell itself: desktop, taskbar, Start menu, and so on.
const SHELL_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "XamlExplorerHostIslandWindow",
    "Windows.UI.Core.CoreWindow",
];

pub fn is_movable(w: &WindowTraits) -> bool {
    if !w.visible || w.cloaked || (w.empty && !w.minimized) {
        return false;
    }
    if SHELL_CLASSES.contains(&w.class.as_str()) {
        return false;
    }
    if w.app_window {
        return true;
    }
    if w.no_activate {
        return false;
    }
    // Owned windows move if they are dialogs or palettes, but not if they are tooltips or menus.
    // What tells them apart is the title bar.
    if w.owned { w.has_caption } else { !w.tool_window }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> WindowTraits {
        WindowTraits {
            class: "Chrome_WidgetWin_1".into(),
            visible: true,
            has_caption: true,
            ..Default::default()
        }
    }

    #[test]
    fn ordinary_and_borderless_windows_are_movable() {
        assert!(is_movable(&app()));
        assert!(is_movable(&WindowTraits { has_caption: false, ..app() }));
    }

    #[test]
    fn hidden_cloaked_or_empty_windows_are_not() {
        assert!(!is_movable(&WindowTraits { visible: false, ..app() }));
        assert!(!is_movable(&WindowTraits { cloaked: true, ..app() }));
        assert!(!is_movable(&WindowTraits { empty: true, ..app() }));
    }

    #[test]
    fn minimized_windows_are_movable_regardless_of_size() {
        assert!(is_movable(&WindowTraits { minimized: true, empty: true, ..app() }));
    }

    #[test]
    fn shell_windows_are_not() {
        for class in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "Windows.UI.Core.CoreWindow",
        ] {
            assert!(!is_movable(&WindowTraits { class: class.into(), ..app() }), "{class}");
        }
    }

    #[test]
    fn overlays_are_not_unless_they_ask_for_a_taskbar_button() {
        assert!(!is_movable(&WindowTraits { no_activate: true, ..app() }));
        assert!(is_movable(&WindowTraits { no_activate: true, app_window: true, ..app() }));
        assert!(!is_movable(&WindowTraits { tool_window: true, has_caption: false, ..app() }));
        assert!(is_movable(&WindowTraits { tool_window: true, app_window: true, ..app() }));
    }

    #[test]
    fn dialogs_and_floating_palettes_follow_but_tooltips_do_not() {
        let owned = WindowTraits { owned: true, ..app() };
        assert!(is_movable(&owned));
        assert!(is_movable(&WindowTraits { tool_window: true, ..owned.clone() }));
        assert!(!is_movable(&WindowTraits { has_caption: false, ..owned }));
    }
}
