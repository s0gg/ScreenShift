//! Drawing of the tray icon.

const BLUE: [f32; 3] = [235.0, 99.0, 37.0]; // B, G, R
const WHITE: [f32; 3] = [255.0; 3];
/// Samples per pixel along each axis, for smooth edges.
const SAMPLES: u32 = 4;

/// A `size`×`size` image of two opposite arrows on blue, as top-down BGRA.
pub fn bgra(size: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let (mut color, mut covered) = ([0.0; 3], 0.0);
            for i in 0..SAMPLES * SAMPLES {
                let at =
                    |p: u32, s: u32| (p as f32 + (s as f32 + 0.5) / SAMPLES as f32) / size as f32;
                if let Some(c) = sample(at(px, i % SAMPLES), at(py, i / SAMPLES)) {
                    color = std::array::from_fn(|k| color[k] + c[k]);
                    covered += 1.0;
                }
            }
            let average = |v: f32| if covered > 0.0 { (v / covered) as u8 } else { 0 };
            let alpha = covered / (SAMPLES * SAMPLES) as f32 * 255.0;
            pixels.extend([average(color[0]), average(color[1]), average(color[2]), alpha as u8]);
        }
    }
    pixels
}

/// Color at coordinates in 0..1, or `None` outside the shape.
fn sample(x: f32, y: f32) -> Option<[f32; 3]> {
    const RADIUS: f32 = 0.2;
    let corner = |v: f32| (RADIUS - v).max(v - (1.0 - RADIUS)).max(0.0);
    if corner(x).hypot(corner(y)) > RADIUS {
        return None;
    }
    // The lower arrow is the upper one rotated by 180 degrees.
    let arrow = right_arrow(x, y) || right_arrow(1.0 - x, 1.0 - y);
    Some(if arrow { WHITE } else { BLUE })
}

fn right_arrow(x: f32, y: f32) -> bool {
    let from_axis = (y - 0.33).abs();
    let shaft = (0.16..0.62).contains(&x) && from_axis < 0.065;
    let head = (0.58..0.86).contains(&x) && from_axis < (0.86 - x) * 0.65;
    shaft || head
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_an_opaque_badge_with_transparent_corners() {
        for size in [16, 20, 32] {
            let image = bgra(size);
            assert_eq!(image.len(), (size * size * 4) as usize);
            let alpha = |x: u32, y: u32| image[((y * size + x) * 4 + 3) as usize];
            assert!(alpha(0, 0) < 128);
            assert!(alpha(size - 1, size - 1) < 128);
            assert_eq!(alpha(size / 2, size / 2), 255);
        }
    }
}
