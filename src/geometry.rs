//! Rectangles and coordinate mapping between monitors.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Distance from the visible frame to the window rectangle on each side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Margins {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn width(&self) -> i32 {
        self.right - self.left
    }

    pub const fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub fn contains(&self, other: &Rect) -> bool {
        self.left <= other.left
            && self.top <= other.top
            && self.right >= other.right
            && self.bottom >= other.bottom
    }

    pub fn offset(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(
            self.left + dx,
            self.top + dy,
            self.right + dx,
            self.bottom + dy,
        )
    }

    /// Margins of `self` (a window rectangle) around `frame`.
    pub fn margins_around(&self, frame: &Rect) -> Margins {
        Margins {
            left: frame.left - self.left,
            top: frame.top - self.top,
            right: self.right - frame.right,
            bottom: self.bottom - frame.bottom,
        }
    }

    pub fn expand(&self, m: Margins) -> Rect {
        Rect::new(
            self.left - m.left,
            self.top - m.top,
            self.right + m.right,
            self.bottom + m.bottom,
        )
    }

    /// Fits the rectangle inside `area`, shrinking it only if it is too large.
    pub fn clamp_into(&self, area: &Rect) -> Rect {
        let (left, right) = clamp_span(self.left, self.right, area.left, area.right);
        let (top, bottom) = clamp_span(self.top, self.bottom, area.top, area.bottom);
        Rect::new(left, top, right, bottom)
    }
}

impl Margins {
    /// Scales the margins to match a change in DPI.
    pub fn scale(&self, from_dpi: u32, to_dpi: u32) -> Margins {
        let scale = |v: i32| mul_div(v, to_dpi as i32, from_dpi as i32);
        Margins {
            left: scale(self.left),
            top: scale(self.top),
            right: scale(self.right),
            bottom: scale(self.bottom),
        }
    }
}

/// `value * num / den` rounded to the nearest integer, or 0 if `den` is not positive.
fn mul_div(value: i32, num: i32, den: i32) -> i32 {
    if den <= 0 {
        return 0;
    }
    let (value, num, den) = (value as i64, num as i64, den as i64);
    (2 * value * num + den).div_euclid(2 * den) as i32
}

fn clamp_span(start: i32, end: i32, min: i32, max: i32) -> (i32, i32) {
    let len = (end - start).min(max - min);
    let start = start.clamp(min, max - len);
    (start, start + len)
}

/// Maps `rect` to `to`, keeping its position and size relative to `from`.
pub fn map_proportional(rect: Rect, from: Rect, to: Rect) -> Rect {
    // Mapping edges rather than sizes keeps adjacent windows free of rounding gaps.
    let x = |v: i32| to.left + mul_div(v - from.left, to.width(), from.width());
    let y = |v: i32| to.top + mul_div(v - from.top, to.height(), from.height());
    Rect::new(x(rect.left), y(rect.top), x(rect.right), y(rect.bottom))
}

/// Maps `rect` to `to` without resizing, keeping the ratio of the space around it.
pub fn map_keep_size(rect: Rect, from: Rect, to: Rect) -> Rect {
    let (w, h) = (rect.width(), rect.height());
    let left = to.left + mul_div(rect.left - from.left, to.width() - w, from.width() - w);
    let top = to.top + mul_div(rect.top - from.top, to.height() - h, from.height() - h);
    Rect::new(left, top, left + w, top + h)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FHD: Rect = Rect::new(0, 0, 1920, 1032);
    const FHD_RIGHT: Rect = Rect::new(1920, 0, 3840, 1032);
    const WUXGA_BELOW: Rect = Rect::new(0, 1080, 1920, 2232);
    const UHD_LEFT: Rect = Rect::new(-3840, 0, 0, 2064);

    #[test]
    fn contains_is_inclusive_of_equal_edges() {
        assert!(FHD.contains(&FHD));
        assert!(FHD.contains(&Rect::new(10, 10, 20, 20)));
        assert!(!FHD.contains(&Rect::new(-1, 0, 20, 20)));
        assert!(!FHD.contains(&Rect::new(0, 0, 20, 1033)));
    }

    #[test]
    fn margins_round_trip_through_expand() {
        let window = Rect::new(100, 100, 600, 400);
        let frame = Rect::new(107, 100, 593, 393);
        let m = window.margins_around(&frame);
        assert_eq!(
            m,
            Margins {
                left: 7,
                top: 0,
                right: 7,
                bottom: 7
            }
        );
        assert_eq!(frame.expand(m), window);
    }

    #[test]
    fn margins_scale_with_dpi() {
        let m = Margins {
            left: 8,
            top: 0,
            right: 8,
            bottom: 8,
        };
        assert_eq!(m.scale(96, 96), m);
        assert_eq!(
            m.scale(96, 144),
            Margins {
                left: 12,
                top: 0,
                right: 12,
                bottom: 12
            }
        );
    }

    #[test]
    fn proportional_map_between_equal_areas_is_a_translation() {
        let r = Rect::new(123, 45, 777, 654);
        assert_eq!(map_proportional(r, FHD, FHD_RIGHT), r.offset(1920, 0));
    }

    #[test]
    fn proportional_map_scales_to_the_target_area() {
        // The left half stays the left half on the target.
        let left_half = Rect::new(0, 0, 960, 1032);
        assert_eq!(
            map_proportional(left_half, FHD, WUXGA_BELOW),
            Rect::new(0, 1080, 960, 2232)
        );
        assert_eq!(
            map_proportional(left_half, FHD, UHD_LEFT),
            Rect::new(-3840, 0, -1920, 2064)
        );
    }

    #[test]
    fn proportional_map_keeps_adjacent_windows_adjacent() {
        let odd = Rect::new(0, 0, 1366, 728);
        for split in [1, 333, 455, 700, 1001] {
            let a = map_proportional(Rect::new(0, 0, split, 728), odd, FHD_RIGHT);
            let b = map_proportional(Rect::new(split, 0, 1366, 728), odd, FHD_RIGHT);
            assert_eq!(a.right, b.left);
        }
    }

    #[test]
    fn keep_size_map_preserves_size_and_margin_ratio() {
        // A centered dialog stays centered on the target.
        let centered = Rect::new(860, 416, 1060, 616);
        let mapped = map_keep_size(centered, FHD, UHD_LEFT);
        assert_eq!((mapped.width(), mapped.height()), (200, 200));
        assert_eq!(mapped, Rect::new(-2020, 932, -1820, 1132));
    }

    #[test]
    fn keep_size_map_handles_window_as_large_as_the_area() {
        // No free space must not cause a division by zero.
        let mapped = map_keep_size(FHD, FHD, UHD_LEFT);
        assert_eq!((mapped.width(), mapped.height()), (1920, 1032));
        assert!(UHD_LEFT.contains(&mapped));
    }

    #[test]
    fn clamp_shifts_a_rect_back_inside() {
        let r = Rect::new(1800, -50, 2100, 150);
        assert_eq!(r.clamp_into(&FHD), Rect::new(1620, 0, 1920, 200));
    }

    #[test]
    fn clamp_shrinks_a_rect_larger_than_the_area() {
        let r = Rect::new(-500, 100, 3000, 300);
        assert_eq!(r.clamp_into(&FHD), Rect::new(0, 100, 1920, 300));
    }
}
