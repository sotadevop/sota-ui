//! Makes icons from very different apps look equally big, and picks a colour from album art.

use crate::glass::Image;

/// Cuts off the empty border many app icons have (Store apps most of all), and returns the rest
/// as a square. Icons that already fill their picture stay as they are.
pub fn trim(icon: &Image) -> Image {
    let (mut left, mut top, mut right, mut bottom) = (icon.width, icon.height, 0, 0);
    for y in 0..icon.height {
        for x in 0..icon.width {
            // Faint pixels are soft shadows; they should not count.
            if icon.at(x, y)[3] > 40 {
                left = left.min(x);
                right = right.max(x + 1);
                top = top.min(y);
                bottom = bottom.max(y + 1);
            }
        }
    }
    if left >= right {
        return icon.clone();
    }
    let size = (right - left).max(bottom - top);
    if size * 100 >= icon.width.max(icon.height) * 92 {
        return icon.clone();
    }
    // Never blow up something tiny: a small logo in a big picture is meant to look small.
    let size = size.max(icon.width.max(icon.height) / 2);
    let x = (left + right) as i32 / 2 - size as i32 / 2;
    let y = (top + bottom) as i32 / 2 - size as i32 / 2;
    let mut out = Image::new(size, size);
    for row in 0..size as i32 {
        for col in 0..size as i32 {
            let (sx, sy) = (x + col, y + row);
            if sx >= 0 && sy >= 0 && (sx as usize) < icon.width && (sy as usize) < icon.height {
                let to = (row as usize * size + col as usize) * 4;
                out.pixels[to..to + 4].copy_from_slice(&icon.at(sx as usize, sy as usize));
            }
        }
    }
    out
}

/// Icons come in three kinds: with colours multiplied by alpha (what we want), with plain
/// colours, and, for very old ones, without any alpha at all, which would make them invisible.
pub fn normalize_alpha(icon: &mut Image) {
    let any = icon.pixels.as_chunks::<4>().0.iter().any(|p| p[3] > 0);
    let plain = icon.pixels.as_chunks::<4>().0.iter().any(|p| p[..3].iter().any(|c| *c > p[3]));
    for p in icon.pixels.as_chunks_mut::<4>().0.iter_mut() {
        if !any {
            p[3] = 255;
        } else if plain {
            let alpha = p[3] as u32;
            p[..3].iter_mut().for_each(|c| *c = ((*c as u32 * alpha + 127) / 255) as u8);
        }
    }
}

/// A bright version of the strongest colour in album art, as red, green, blue from 0 to 1.
/// Gray covers give `None`.
pub fn accent(art: &Image) -> Option<[f32; 3]> {
    let small = art.shrink_to(24, 24);
    let mut sum = [0f32; 3];
    let mut weight = 0f32;
    for p in small.pixels.as_chunks::<4>().0.iter() {
        let rgb = [p[2] as f32 / 255.0, p[1] as f32 / 255.0, p[0] as f32 / 255.0];
        let max = rgb.iter().cloned().fold(0.0, f32::max);
        let min = rgb.iter().cloned().fold(1.0, f32::min);
        let w = (max - min).powi(3); // strong colours count much more than dull ones
        (0..3).for_each(|c| sum[c] += rgb[c] * w);
        weight += w;
    }
    if weight / (small.width * small.height) as f32 <= 0.002 {
        return None;
    }
    let mut rgb = sum.map(|s| s / weight);
    let max = rgb.iter().cloned().fold(0.0, f32::max);
    // As bright as it gets, and a bit towards white, so it is easy to see on dark glass.
    rgb = rgb.map(|c| c / max * 0.8 + 0.2);
    Some(rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_square(size: usize, from: usize, to: usize) -> Image {
        let mut img = Image::new(size, size);
        for y in from..to {
            for x in from..to {
                img.pixels[(y * size + x) * 4..][..4].copy_from_slice(&[1, 2, 3, 255]);
            }
        }
        img
    }

    #[test]
    fn trims_borders() {
        let t = trim(&with_square(100, 20, 80));
        assert_eq!((t.width, t.at(0, 0)[3], t.at(59, 59)[3]), (60, 255, 255));
        assert_eq!(trim(&with_square(100, 2, 98)).width, 100); // full already
        assert_eq!(trim(&with_square(100, 45, 55)).width, 50); // tiny logo stays smallish
        assert_eq!(trim(&Image::new(10, 10)), Image::new(10, 10)); // nothing in it
    }

    #[test]
    fn trims_at_the_corner_without_panic() {
        let mut img = Image::new(100, 100);
        img.pixels[3] = 255;
        assert_eq!(trim(&img).width, 50);
    }

    #[test]
    fn alpha_kinds() {
        let fixed = |p: [u8; 4]| {
            let mut img = Image::filled(1, 1, p);
            normalize_alpha(&mut img);
            img.at(0, 0)
        };
        assert_eq!(fixed([9, 9, 9, 0]), [9, 9, 9, 255]); // no alpha at all
        assert_eq!(fixed([200, 100, 0, 128]), [100, 50, 0, 128]); // plain colours
        assert_eq!(fixed([100, 50, 0, 128]), [100, 50, 0, 128]); // already right
    }

    #[test]
    fn accents() {
        assert_eq!(accent(&Image::filled(30, 30, [90, 90, 90, 255])), None);
        let [r, g, b] = accent(&Image::filled(30, 30, [20, 20, 120, 255])).unwrap();
        assert!(r > 0.95 && g < 0.5 && b < 0.5);
    }
}
