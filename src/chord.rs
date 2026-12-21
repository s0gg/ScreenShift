//! State transitions for typing monitor numbers after a leader hotkey.

use crate::command::Command;
use crate::model::MonitorNumber;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Move,
    Swap,
}

/// Waiting for input. Once `first` is set, the second number is expected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pending {
    pub kind: Kind,
    pub first: Option<MonitorNumber>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Wait for a number.
    Wait(Pending),
    Execute(Command),
    /// Stop without doing anything.
    Cancel,
}

/// A leader hotkey was pressed. `current` is the state if input was already in progress.
pub fn start(kind: Kind, current: Option<Pending>, monitors: &[MonitorNumber]) -> Step {
    if current.is_some_and(|p| p.kind == kind) {
        return Step::Cancel;
    }
    match (kind, monitors) {
        (_, [] | [_]) => Step::Cancel,
        // With only two monitors there is nothing to choose.
        (Kind::Swap, &[a, b]) => Step::Execute(Command::Swap { a, b }),
        _ => Step::Wait(Pending { kind, first: None }),
    }
}

/// A number key was pressed.
pub fn digit(pending: Pending, number: MonitorNumber, monitors: &[MonitorNumber]) -> Step {
    if !monitors.contains(&number) || pending.first == Some(number) {
        return Step::Wait(pending);
    }
    let command = |first, second| match pending.kind {
        Kind::Move => Command::Move { from: first, to: second },
        Kind::Swap => Command::Swap { a: first, b: second },
    };
    if let Some(first) = pending.first {
        return Step::Execute(command(first, number));
    }
    let mut others = monitors.iter().copied().filter(|&m| m != number);
    match (others.next(), others.next()) {
        (Some(only), None) => Step::Execute(command(number, only)),
        _ => Step::Wait(Pending { first: Some(number), ..pending }),
    }
}

/// Prompt shown on `monitor` while waiting for input.
pub fn caption(pending: Pending, monitor: MonitorNumber) -> &'static str {
    match (pending.kind, pending.first) {
        (Kind::Move, None) => "Move from?",
        (Kind::Move, Some(first)) if first == monitor => "Source",
        (Kind::Move, Some(_)) => "Move here?",
        (Kind::Swap, None) => "Swap which?",
        (Kind::Swap, Some(first)) if first == monitor => "Swapping",
        (Kind::Swap, Some(_)) => "Swap with this?",
    }
}

/// Number for the virtual key code of a digit key, on the top row or the numpad.
pub fn digit_from_key(vk: u16) -> Option<MonitorNumber> {
    match vk {
        0x31..=0x39 => Some((vk - 0x30) as MonitorNumber),
        0x61..=0x69 => Some((vk - 0x60) as MonitorNumber),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captions_tell_what_each_number_means() {
        assert_eq!(caption(pending(Kind::Move, None), 1), "Move from?");
        assert_eq!(caption(pending(Kind::Move, Some(1)), 1), "Source");
        assert_eq!(caption(pending(Kind::Move, Some(1)), 2), "Move here?");
        assert_eq!(caption(pending(Kind::Swap, None), 1), "Swap which?");
        assert_eq!(caption(pending(Kind::Swap, Some(1)), 1), "Swapping");
        assert_eq!(caption(pending(Kind::Swap, Some(1)), 2), "Swap with this?");
    }

    #[test]
    fn digits_come_from_the_top_row_and_the_numpad() {
        assert_eq!(digit_from_key(0x31), Some(1));
        assert_eq!(digit_from_key(0x39), Some(9));
        assert_eq!(digit_from_key(0x61), Some(1));
        assert_eq!(digit_from_key(0x69), Some(9));
        for other in [0x1B, 0x30, 0x41, 0x60, 0x6A] {
            assert_eq!(digit_from_key(other), None);
        }
    }

    const FOUR: &[u8] = &[1, 2, 3, 4];
    const TWO: &[u8] = &[1, 2];

    fn pending(kind: Kind, first: Option<u8>) -> Pending {
        Pending { kind, first }
    }

    #[test]
    fn leader_then_two_digits_moves() {
        let start = start(Kind::Move, None, FOUR);
        assert_eq!(start, Step::Wait(pending(Kind::Move, None)));
        let first = digit(pending(Kind::Move, None), 1, FOUR);
        assert_eq!(first, Step::Wait(pending(Kind::Move, Some(1))));
        let second = digit(pending(Kind::Move, Some(1)), 3, FOUR);
        assert_eq!(second, Step::Execute(Command::Move { from: 1, to: 3 }));
    }

    #[test]
    fn leader_then_two_digits_swaps() {
        let second = digit(pending(Kind::Swap, Some(4)), 2, FOUR);
        assert_eq!(second, Step::Execute(Command::Swap { a: 4, b: 2 }));
    }

    #[test]
    fn invalid_digits_are_ignored() {
        for first in [None, Some(1)] {
            let p = pending(Kind::Move, first);
            assert_eq!(digit(p, 5, FOUR), Step::Wait(p));
        }
        // The source itself is ignored as well.
        let p = pending(Kind::Move, Some(1));
        assert_eq!(digit(p, 1, FOUR), Step::Wait(p));
    }

    #[test]
    fn two_monitors_skip_the_obvious_choices() {
        assert_eq!(start(Kind::Swap, None, TWO), Step::Execute(Command::Swap { a: 1, b: 2 }));
        assert_eq!(start(Kind::Move, None, TWO), Step::Wait(pending(Kind::Move, None)));
        assert_eq!(
            digit(pending(Kind::Move, None), 2, TWO),
            Step::Execute(Command::Move { from: 2, to: 1 })
        );
    }

    #[test]
    fn single_monitor_has_nothing_to_do() {
        assert_eq!(start(Kind::Move, None, &[1]), Step::Cancel);
        assert_eq!(start(Kind::Swap, None, &[1]), Step::Cancel);
    }

    #[test]
    fn pressing_a_leader_again_cancels_or_switches() {
        let current = Some(pending(Kind::Move, Some(1)));
        assert_eq!(start(Kind::Move, current, FOUR), Step::Cancel);
        assert_eq!(start(Kind::Swap, current, FOUR), Step::Wait(pending(Kind::Swap, None)));
    }
}
