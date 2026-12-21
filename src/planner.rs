//! Decides where each window goes for a given snapshot and command.

use crate::command::{Command, CommandError};
use crate::geometry::{Rect, map_keep_size, map_proportional};
use crate::model::{Monitor, Placement, ShowState, Snapshot, Window};

pub fn plan(snapshot: &Snapshot, command: Command) -> Result<Vec<Placement>, CommandError> {
    command.ensure_distinct()?;
    let find = |n| {
        snapshot
            .monitors
            .iter()
            .find(|m| m.number == n)
            .ok_or(CommandError::NoSuchMonitor(n))
    };
    let (first, second) = command.monitors();
    let (first, second) = (find(first)?, find(second)?);

    Ok(snapshot
        .windows
        .iter()
        .filter_map(|w| {
            if w.monitor == first.number {
                Some(place(w, first, second))
            } else if w.monitor == second.number && matches!(command, Command::Swap { .. }) {
                Some(place(w, second, first))
            } else {
                None
            }
        })
        .collect())
}

fn place(window: &Window, from: &Monitor, to: &Monitor) -> Placement {
    Placement {
        window: window.id,
        target: to.number,
        state: window.state,
        rect: place_current(window, from, to),
        normal_rect: place_within_work(window.normal_rect, window.resizable, from, to),
        dpi_changes: from.dpi != to.dpi,
    }
}

/// Target for the current rectangle: maps the visible frame, then adds the invisible borders back.
fn place_current(window: &Window, from: &Monitor, to: &Monitor) -> Rect {
    let margins = window
        .rect
        .margins_around(&window.frame)
        .scale(from.dpi, to.dpi);
    let frame = if window.frame.contains(&from.bounds) {
        to.bounds
    } else {
        let stretch = window.resizable || window.state == ShowState::Maximized;
        place_within_work(window.frame, stretch, from, to)
    };
    frame.expand(margins)
}

/// Maps between work areas and keeps the result within the target monitor.
fn place_within_work(rect: Rect, stretch: bool, from: &Monitor, to: &Monitor) -> Rect {
    let map = if stretch {
        map_proportional
    } else {
        map_keep_size
    };
    map(rect, from.work, to.work).clamp_into(&to.work)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;
    use crate::model::{Monitor, ShowState, Window, WindowId};

    fn monitor(number: u8, bounds: Rect, dpi: u32) -> Monitor {
        Monitor {
            number,
            device: format!(r"\\.\DISPLAY{number}"),
            bounds,
            work: Rect {
                bottom: bounds.bottom - 48,
                ..bounds
            },
            dpi,
            primary: number == 1,
        }
    }

    /// 1: FHD / 2: FHD to the right / 3: WUXGA below / 4: 4K to the left (150%)
    fn monitors() -> Vec<Monitor> {
        vec![
            monitor(1, Rect::new(0, 0, 1920, 1080), 96),
            monitor(2, Rect::new(1920, 0, 3840, 1080), 96),
            monitor(3, Rect::new(0, 1080, 1920, 2280), 96),
            monitor(4, Rect::new(-3840, 0, 0, 2160), 144),
        ]
    }

    fn window(id: isize, monitor: u8, rect: Rect) -> Window {
        Window {
            id: WindowId(id),
            pid: 1,
            title: format!("w{id}"),
            monitor,
            state: ShowState::Normal,
            rect,
            frame: rect,
            normal_rect: rect,
            resizable: true,
        }
    }

    fn snapshot(windows: Vec<Window>) -> Snapshot {
        Snapshot {
            monitors: monitors(),
            windows,
        }
    }

    fn single(window: Window, to: u8) -> Placement {
        let from = window.monitor;
        let plan = plan(&snapshot(vec![window]), Command::Move { from, to }).unwrap();
        assert_eq!(plan.len(), 1);
        plan.into_iter().next().unwrap()
    }

    #[test]
    fn move_affects_only_windows_on_the_source_monitor() {
        let s = snapshot(vec![
            window(10, 1, Rect::new(0, 0, 500, 500)),
            window(11, 2, Rect::new(2000, 0, 2500, 500)),
            window(12, 1, Rect::new(100, 100, 700, 600)),
        ]);
        let p = plan(&s, Command::Move { from: 1, to: 2 }).unwrap();
        assert_eq!(
            p.iter().map(|p| (p.window.0, p.target)).collect::<Vec<_>>(),
            [(10, 2), (12, 2)]
        );
        assert_eq!(p[0].rect, Rect::new(1920, 0, 2420, 500));
        assert_eq!(p[1].rect, Rect::new(2020, 100, 2620, 600));
        assert!(!p[0].dpi_changes);
    }

    #[test]
    fn swap_exchanges_both_monitors_and_leaves_others_alone() {
        let s = snapshot(vec![
            window(10, 1, Rect::new(0, 0, 500, 500)),
            window(11, 2, Rect::new(2000, 0, 2500, 500)),
            window(12, 3, Rect::new(0, 1100, 500, 1500)),
        ]);
        let p = plan(&s, Command::Swap { a: 1, b: 2 }).unwrap();
        assert_eq!(
            p.iter().map(|p| (p.window.0, p.target)).collect::<Vec<_>>(),
            [(10, 2), (11, 1)]
        );
        assert_eq!(p[1].rect, Rect::new(80, 0, 580, 500));
    }

    #[test]
    fn unknown_monitor_is_an_error() {
        let s = snapshot(vec![]);
        assert_eq!(
            plan(&s, Command::Move { from: 9, to: 1 }),
            Err(CommandError::NoSuchMonitor(9))
        );
        assert_eq!(
            plan(&s, Command::Swap { a: 1, b: 7 }),
            Err(CommandError::NoSuchMonitor(7))
        );
    }

    #[test]
    fn same_monitor_is_an_error() {
        let s = snapshot(vec![]);
        assert_eq!(
            plan(&s, Command::Move { from: 1, to: 1 }),
            Err(CommandError::SameMonitor(1))
        );
    }

    #[test]
    fn half_screen_window_fills_half_of_the_target_despite_invisible_borders() {
        // The visible frame is exactly the left half. Invisible borders must not be stretched.
        let mut w = window(1, 1, Rect::new(-7, 0, 967, 1039));
        w.frame = Rect::new(0, 0, 960, 1032);
        assert_eq!(single(w, 3).rect, Rect::new(-7, 1080, 967, 2239));
    }

    #[test]
    fn maximized_window_fills_the_target_and_remaps_its_normal_rect() {
        let mut w = window(1, 1, Rect::new(-8, -8, 1928, 1040));
        w.frame = Rect::new(0, 0, 1920, 1032);
        w.normal_rect = Rect::new(100, 100, 600, 400);
        w.state = ShowState::Maximized;
        let p = single(w, 2);
        assert_eq!(p.state, ShowState::Maximized);
        assert_eq!(p.rect, Rect::new(1912, -8, 3848, 1040));
        assert_eq!(p.normal_rect, Rect::new(2020, 100, 2520, 400));
    }

    #[test]
    fn maximized_window_scales_borders_across_dpi() {
        let mut w = window(1, 1, Rect::new(-8, -8, 1928, 1040));
        w.frame = Rect::new(0, 0, 1920, 1032);
        w.state = ShowState::Maximized;
        let p = single(w, 4);
        assert!(p.dpi_changes);
        assert_eq!(p.rect, Rect::new(-3852, -12, 12, 2124));
    }

    #[test]
    fn maximized_window_fills_the_target_even_if_not_resizable() {
        let mut w = window(1, 1, Rect::new(0, 0, 1920, 1032));
        w.state = ShowState::Maximized;
        w.resizable = false;
        assert_eq!(single(w, 3).rect, Rect::new(0, 1080, 1920, 2232));
    }

    #[test]
    fn minimized_window_keeps_its_state_and_moves_its_normal_rect() {
        let mut w = window(1, 1, Rect::new(-32000, -32000, -31840, -31972));
        w.normal_rect = Rect::new(100, 100, 600, 400);
        w.state = ShowState::Minimized {
            restore_to_maximized: true,
        };
        let p = single(w, 2);
        assert_eq!(
            p.state,
            ShowState::Minimized {
                restore_to_maximized: true
            }
        );
        assert_eq!(p.normal_rect, Rect::new(2020, 100, 2520, 400));
    }

    #[test]
    fn fixed_size_window_keeps_its_size() {
        let mut w = window(1, 1, Rect::new(860, 416, 1060, 616));
        w.resizable = false;
        let p = single(w, 3);
        assert_eq!((p.rect.width(), p.rect.height()), (200, 200));
        assert_eq!(p.rect, Rect::new(860, 1556, 1060, 1756));
    }

    #[test]
    fn fullscreen_window_covers_the_whole_target_monitor() {
        // Fullscreen windows cover the taskbar, so they map to the monitor, not its work area.
        let mut w = window(1, 1, Rect::new(0, 0, 1920, 1080));
        w.resizable = false;
        assert_eq!(single(w, 3).rect, Rect::new(0, 1080, 1920, 2280));
    }

    #[test]
    fn window_straddling_monitors_ends_up_entirely_on_the_target() {
        let w = window(1, 1, Rect::new(1200, 300, 2200, 900));
        assert_eq!(single(w, 3).rect.right, 1920);
        let w = window(1, 1, Rect::new(-300, -20, 700, 500));
        let p = single(w, 2);
        assert_eq!(p.rect, Rect::new(1920, 0, 2920, 520));
    }

    #[test]
    fn stale_normal_rect_on_another_monitor_is_pulled_onto_the_target() {
        let mut w = window(1, 1, Rect::new(0, 0, 1920, 1032));
        w.state = ShowState::Maximized;
        w.normal_rect = Rect::new(2500, 1500, 3000, 1900);
        let p = single(w, 2);
        assert!(
            Rect::new(1920, 0, 3840, 1032).contains(&p.normal_rect),
            "{:?}",
            p.normal_rect
        );
    }

    #[test]
    fn swapping_twice_restores_the_original_layout() {
        let rects = [Rect::new(13, 27, 801, 655), Rect::new(1950, 40, 3000, 900)];
        let mut s = snapshot(vec![window(1, 1, rects[0]), window(2, 2, rects[1])]);
        for _ in 0..2 {
            for p in plan(&s, Command::Swap { a: 1, b: 2 }).unwrap() {
                let w = s.windows.iter_mut().find(|w| w.id == p.window).unwrap();
                (w.rect, w.frame, w.normal_rect, w.monitor) =
                    (p.rect, p.rect, p.normal_rect, p.target);
            }
        }
        assert_eq!([s.windows[0].rect, s.windows[1].rect], rects);
    }
}
