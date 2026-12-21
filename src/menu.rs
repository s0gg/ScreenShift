//! Contents of the tray menu.

use crate::command::Command;
use crate::model::Monitor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Run(Command),
    ShowNumbers,
    OpenConfig,
    ReloadConfig,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Action { label: String, action: Action },
    Submenu { label: String, items: Vec<Item> },
    Separator,
}

pub fn build(monitors: &[Monitor]) -> Vec<Item> {
    let mut items = Vec::new();
    if monitors.len() > 1 {
        items.extend(
            monitors
                .iter()
                .map(|m| Item::Submenu { label: monitor_label(m), items: transfers(m, monitors) }),
        );
        items.push(Item::Separator);
    }
    items.extend([
        action("Show monitor numbers", Action::ShowNumbers),
        action("Open settings file", Action::OpenConfig),
        action("Reload settings", Action::ReloadConfig),
        Item::Separator,
        action("Quit", Action::Quit),
    ]);
    items
}

fn action(label: impl Into<String>, action: Action) -> Item {
    Item::Action { label: label.into(), action }
}

fn monitor_label(m: &Monitor) -> String {
    let primary = if m.primary { ", primary" } else { "" };
    format!("Monitor {} ({}×{}{primary})", m.number, m.bounds.width(), m.bounds.height())
}

fn transfers(from: &Monitor, monitors: &[Monitor]) -> Vec<Item> {
    let from = from.number;
    let others = || monitors.iter().map(|m| m.number).filter(move |&n| n != from);
    let moves = others().map(|to| {
        action(format!("Move all to monitor {to}"), Action::Run(Command::Move { from, to }))
    });
    let swaps = others().map(|b| {
        action(format!("Swap with monitor {b}"), Action::Run(Command::Swap { a: from, b }))
    });
    moves.chain([Item::Separator]).chain(swaps).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;

    fn monitors(n: u8) -> Vec<Monitor> {
        (1..=n)
            .map(|number| Monitor {
                number,
                device: String::new(),
                bounds: Rect::new(0, 0, 1920, 1080),
                work: Rect::new(0, 0, 1920, 1032),
                dpi: 96,
                primary: number == 2,
            })
            .collect()
    }

    fn submenus(items: &[Item]) -> Vec<(&str, &[Item])> {
        items
            .iter()
            .filter_map(|i| match i {
                Item::Submenu { label, items } => Some((label.as_str(), items.as_slice())),
                _ => None,
            })
            .collect()
    }

    fn labels(items: &[Item]) -> Vec<&str> {
        items
            .iter()
            .map(|i| match i {
                Item::Action { label, .. } | Item::Submenu { label, .. } => label.as_str(),
                Item::Separator => "---",
            })
            .collect()
    }

    #[test]
    fn each_monitor_offers_moves_and_swaps_with_the_others() {
        let menu = build(&monitors(3));
        let subs = submenus(&menu);
        assert_eq!(
            subs.iter().map(|s| s.0).collect::<Vec<_>>(),
            ["Monitor 1 (1920×1080)", "Monitor 2 (1920×1080, primary)", "Monitor 3 (1920×1080)"]
        );
        assert_eq!(
            labels(subs[1].1),
            [
                "Move all to monitor 1",
                "Move all to monitor 3",
                "---",
                "Swap with monitor 1",
                "Swap with monitor 3",
            ]
        );
        let Item::Action { action, .. } = &subs[1].1[1] else { panic!() };
        assert_eq!(*action, Action::Run(Command::Move { from: 2, to: 3 }));
        let Item::Action { action, .. } = &subs[1].1[3] else { panic!() };
        assert_eq!(*action, Action::Run(Command::Swap { a: 2, b: 1 }));
    }

    #[test]
    fn common_actions_follow_the_monitors() {
        let menu = build(&monitors(2));
        assert_eq!(
            labels(&menu)[2..],
            ["---", "Show monitor numbers", "Open settings file", "Reload settings", "---", "Quit",]
        );
    }

    #[test]
    fn single_monitor_has_no_transfer_menus() {
        let menu = build(&monitors(1));
        assert!(submenus(&menu).is_empty());
        assert_eq!(labels(&menu)[0], "Show monitor numbers");
    }
}
