//! Numbering of monitors.

/// Sorts monitors by the number in their device name (such as `\\.\DISPLAY3`).
///
/// Only the order matters: numbers can have gaps, for example after reinstalling a driver,
/// while users see consecutive numbers starting at 1.
pub fn sort_by_display_number<T>(monitors: &mut [T], device: impl Fn(&T) -> &str) {
    monitors.sort_by_key(|m| display_number(device(m)).unwrap_or(u32::MAX));
}

fn display_number(device: &str) -> Option<u32> {
    device.rsplit_once("DISPLAY")?.1.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_numerically_not_lexically() {
        let mut v = vec![r"\\.\DISPLAY10", r"\\.\DISPLAY2", r"\\.\DISPLAY1"];
        sort_by_display_number(&mut v, |s| s);
        assert_eq!(v, [r"\\.\DISPLAY1", r"\\.\DISPLAY2", r"\\.\DISPLAY10"]);
    }

    #[test]
    fn unknown_names_come_last() {
        let mut v = vec!["WinDisc", r"\\.\DISPLAY2"];
        sort_by_display_number(&mut v, |s| s);
        assert_eq!(v, [r"\\.\DISPLAY2", "WinDisc"]);
    }
}
