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

/// The icon as an `.ico` file containing one image per size.
pub fn ico(sizes: &[u32]) -> Vec<u8> {
    const HEADER: usize = 6;
    const ENTRY: usize = 16;
    let images: Vec<_> = sizes.iter().map(|&size| dib(size)).collect();

    let mut file = Vec::new();
    for field in [0, 1, sizes.len() as u16] {
        file.extend(field.to_le_bytes());
    }
    let mut offset = HEADER + ENTRY * sizes.len();
    for (&size, image) in sizes.iter().zip(&images) {
        // 256 is stored as 0, which is what truncation gives.
        file.extend([size as u8, size as u8, 0, 0]);
        file.extend([1u16, 32].iter().flat_map(|v| v.to_le_bytes()));
        file.extend([image.len() as u32, offset as u32].iter().flat_map(|v| v.to_le_bytes()));
        offset += image.len();
    }
    file.extend(images.concat());
    file
}

/// One image of an `.ico` file: a bitmap header, bottom-up pixels, and an empty mask.
fn dib(size: u32) -> Vec<u8> {
    let pixels = bgra(size);
    let mask = vec![0; (size.div_ceil(32) * 4 * size) as usize];
    // The height covers both the pixels and the mask.
    let header = [40, size, size * 2, 1 | 32 << 16, 0, pixels.len() as u32, 0, 0, 0, 0];
    let mut image: Vec<u8> = header.iter().flat_map(|v| v.to_le_bytes()).collect();
    image.extend(pixels.chunks_exact((size * 4) as usize).rev().flatten());
    image.extend(mask);
    image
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
    fn ico_lists_every_size_and_points_at_its_pixels() {
        let sizes = [16, 48, 256];
        let file = ico(&sizes);
        let u16_at = |i: usize| u16::from_le_bytes([file[i], file[i + 1]]) as usize;
        let u32_at = |i: usize| u32::from_le_bytes(file[i..i + 4].try_into().unwrap()) as usize;

        assert_eq!((u16_at(0), u16_at(2), u16_at(4)), (0, 1, sizes.len()));
        let mut expected_offset = 6 + 16 * sizes.len();
        for (i, &size) in sizes.iter().enumerate() {
            let entry = 6 + 16 * i;
            // 256 does not fit in a byte and is stored as 0.
            assert_eq!(u32::from(file[entry]), size % 256);
            assert_eq!(u32::from(file[entry + 1]), size % 256);
            assert_eq!(u16_at(entry + 6), 32);
            let (length, offset) = (u32_at(entry + 8), u32_at(entry + 12));
            assert_eq!(offset, expected_offset);
            expected_offset += length;

            let size = size as usize;
            assert_eq!(u32_at(offset), 40);
            assert_eq!((u32_at(offset + 4), u32_at(offset + 8)), (size, size * 2));
            // Rows are stored bottom-up, unlike in `bgra`.
            let pixels = &file[offset + 40..offset + 40 + size * size * 4];
            let image = bgra(size as u32);
            assert_eq!(pixels[..size * 4], image[(size - 1) * size * 4..]);
            assert_eq!(pixels[(size - 1) * size * 4..], image[..size * 4]);
            // The mask follows, one bit per pixel in rows padded to 4 bytes.
            assert_eq!(length, 40 + size * size * 4 + size.div_ceil(32) * 4 * size);
        }
        assert_eq!(file.len(), expected_offset);
    }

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
