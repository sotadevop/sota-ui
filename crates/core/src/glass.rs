//! The dark glass: a strongly blurred picture of what is behind a panel, and its soft shadow.
//!
//! Windows can blur what is behind a window live, but only with its own fixed corner size, and
//! the graphics card has to redo it for every frame. sotaUI blurs one small copy once and keeps
//! it. After this much blur nobody can tell a small copy from a full-size one.

/// A picture with 4 bytes per pixel: blue, green, red, alpha. Colours are already multiplied by
/// alpha, which is what Direct2D and Windows expect.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Image {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, pixels: vec![0; width * height * 4] }
    }

    pub fn filled(width: usize, height: usize, bgra: [u8; 4]) -> Self {
        Self { width, height, pixels: bgra.repeat(width * height) }
    }

    pub fn from_pixels(width: usize, height: usize, pixels: Vec<u8>) -> Option<Self> {
        (width > 0 && height > 0 && pixels.len() == width * height * 4).then_some(Self { width, height, pixels })
    }

    pub fn is_empty(&self) -> bool {
        self.pixels.is_empty()
    }

    pub fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * self.width + x) * 4;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2], self.pixels[i + 3]]
    }

    /// Cuts out a rectangle. Parts outside the picture repeat its edge.
    pub fn crop(&self, x: i32, y: i32, width: usize, height: usize) -> Self {
        let mut out = Self::new(width, height);
        if self.is_empty() {
            return out;
        }
        for row in 0..height {
            let sy = (y + row as i32).clamp(0, self.height as i32 - 1) as usize;
            for col in 0..width {
                let sx = (x + col as i32).clamp(0, self.width as i32 - 1) as usize;
                let (from, to) = ((sy * self.width + sx) * 4, (row * width + col) * 4);
                out.pixels[to..to + 4].copy_from_slice(&self.pixels[from..from + 4]);
            }
        }
        out
    }

    /// Makes the picture smaller by averaging, so nothing flickers or gets jagged.
    pub fn shrink_to(&self, width: usize, height: usize) -> Self {
        if self.is_empty() || (width >= self.width && height >= self.height) {
            return self.clone();
        }
        let (width, height) = (width.clamp(1, self.width), height.clamp(1, self.height));
        let mut out = Self::new(width, height);
        for y in 0..height {
            let (top, bottom) = span(y, height, self.height);
            for x in 0..width {
                let (left, right) = span(x, width, self.width);
                let mut sum = [0u32; 4];
                for sy in top..bottom {
                    let row = &self.pixels[(sy * self.width + left) * 4..(sy * self.width + right) * 4];
                    for p in row.as_chunks::<4>().0.iter() {
                        for c in 0..4 {
                            sum[c] += p[c] as u32;
                        }
                    }
                }
                let n = ((bottom - top) * (right - left)) as u32;
                for c in 0..4 {
                    out.pixels[(y * width + x) * 4 + c] = ((sum[c] + n / 2) / n) as u8;
                }
            }
        }
        out
    }

    /// Three box blurs in a row look the same as a true Gaussian blur and cost far less.
    pub fn blur(&mut self, radius: usize) {
        if radius == 0 || self.is_empty() {
            return;
        }
        let mut other = vec![0; self.pixels.len()];
        for _ in 0..3 {
            box_blur(&self.pixels, &mut other, self.width, self.height, 4, radius, true);
            box_blur(&other, &mut self.pixels, self.width, self.height, 4, radius, false);
        }
    }

    /// 1 leaves colours alone, more makes them stronger.
    pub fn saturate(&mut self, by: f32) {
        for p in self.pixels.as_chunks_mut::<4>().0.iter_mut() {
            let gray = 0.114 * p[0] as f32 + 0.587 * p[1] as f32 + 0.299 * p[2] as f32;
            let alpha = p[3] as f32;
            for c in &mut p[..3] {
                *c = (gray + (*c as f32 - gray) * by).clamp(0.0, alpha) as u8;
            }
        }
    }
}

fn span(i: usize, small: usize, big: usize) -> (usize, usize) {
    let from = i * big / small;
    (from, ((i + 1) * big / small).max(from + 1))
}

/// One pass of a sliding average. It costs the same for every radius.
fn box_blur(src: &[u8], dst: &mut [u8], w: usize, h: usize, channels: usize, radius: usize, across: bool) {
    let (lines, length, step, next) = if across { (h, w, channels, w * channels) } else { (w, h, w * channels, channels) };
    let window = (2 * radius + 1) as u32;
    for line in 0..lines {
        for c in 0..channels {
            let start = line * next + c;
            let get = |i: isize| src[start + i.clamp(0, length as isize - 1) as usize * step] as u32;
            let r = radius as isize;
            let mut sum: u32 = (-r..=r).map(get).sum();
            for i in 0..length {
                dst[start + i * step] = ((sum + window / 2) / window) as u8;
                sum = sum + get(i as isize + r + 1) - get(i as isize - r);
            }
        }
    }
}

/// The blurred picture for behind a panel. `blur` is the blur radius in pixels of `behind`.
/// The result is an eighth of the size; Direct2D stretches it smoothly.
pub fn frost(behind: &Image, blur: f32, saturation: f32) -> Image {
    let mut small = behind.shrink_to((behind.width / 8).max(1), (behind.height / 8).max(1));
    // A screenshot can come without alpha. Glass is never see-through by itself.
    small.pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
    small.blur(((blur / 8.0 / 2.0).round() as usize).max(1));
    small.saturate(saturation);
    small
}

/// A soft shadow of rounded rectangles as a premultiplied picture. Each rectangle is
/// `(x, y, width, height)` in pixels. The area right under the rectangles is left empty,
/// because the glass above is slightly see-through and would get too dark.
pub fn shadow(
    width: usize,
    height: usize,
    rects: &[(f32, f32, f32, f32)],
    corner: f32,
    drop: f32,
    blur: f32,
    rgba: [f32; 4],
) -> Image {
    // At a quarter of the size: a shadow has no detail, and this is 16 times less work.
    const Q: usize = 4;
    let (w, h) = (width.div_ceil(Q).max(1), height.div_ceil(Q).max(1));
    let mut mask = vec![0u8; w * h];
    for (i, m) in mask.iter_mut().enumerate() {
        let (x, y) = (((i % w) as f32 + 0.5) * Q as f32, ((i / w) as f32 + 0.5) * Q as f32);
        let cover = rects.iter().map(|r| coverage(x, y - drop, *r, corner, Q as f32)).fold(0.0, f32::max);
        *m = (cover * 255.0) as u8;
    }
    let radius = ((blur / 2.0 / Q as f32).round() as usize).max(1);
    let mut other = vec![0u8; mask.len()];
    for _ in 0..3 {
        box_blur(&mask, &mut other, w, h, 1, radius, true);
        box_blur(&other, &mut mask, w, h, 1, radius, false);
    }
    let mut out = Image::new(width, height);
    for y in 0..height {
        let py = y as f32 + 0.5;
        // Most of the picture is the empty part under the glass. It is skipped: only at the height
        // of the round corners it starts a little further in.
        let empty = rects.iter().find(|r| py > r.1 + 1.0 && py < r.1 + r.3 - 1.0).map(|r| {
            let straight = py > r.1 + corner && py < r.1 + r.3 - corner;
            let side = if straight { 1.0 } else { corner + 1.0 };
            ((r.0 + side).ceil() as usize, (r.0 + r.2 - side).max(0.0) as usize)
        });
        let mut x = 0;
        while x < width {
            if let Some((from, to)) = empty
                && x == from
                && to > from
            {
                x = to;
                continue;
            }
            let px = x as f32 + 0.5;
            let hole = rects.iter().map(|r| coverage(px, py, *r, corner, 1.0)).fold(0.0, f32::max);
            let alpha = sample(&mask, w, h, px / Q as f32 - 0.5, py / Q as f32 - 0.5) / 255.0 * rgba[3] * (1.0 - hole);
            let i = (y * width + x) * 4;
            for (c, v) in [rgba[2], rgba[1], rgba[0], 1.0].into_iter().enumerate() {
                out.pixels[i + c] = (v * alpha * 255.0 + 0.5) as u8;
            }
            x += 1;
        }
    }
    out
}

/// How much of a pixel lies inside a rounded rectangle: 1 inside, 0 outside, smooth at the edge.
fn coverage(x: f32, y: f32, (rx, ry, rw, rh): (f32, f32, f32, f32), corner: f32, soft: f32) -> f32 {
    let dx = (x - rx - rw / 2.0).abs() - (rw / 2.0 - corner);
    let dy = (y - ry - rh / 2.0).abs() - (rh / 2.0 - corner);
    let distance = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - corner;
    (0.5 - distance / soft).clamp(0.0, 1.0)
}

fn sample(mask: &[u8], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let (x, y) = (x.clamp(0.0, (w - 1) as f32), y.clamp(0.0, (h - 1) as f32));
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |x: usize, y: usize| mask[y * w + x] as f32;
    (at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx) * (1.0 - fy) + (at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx) * fy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_is_empty_under_the_glass_and_soft_around_it() {
        for rects in [vec![(40.0, 30.0, 120.0, 60.0)], vec![(20.0, 30.0, 60.0, 60.0), (110.0, 30.0, 70.0, 60.0)]] {
            let image = shadow(200, 140, &rects, 14.0, 6.0, 20.0, [0.0, 0.0, 0.0, 0.5]);
            for y in 0..140 {
                for x in 0..200 {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let hole = rects.iter().map(|r| coverage(px, py, *r, 14.0, 1.0)).fold(0.0, f32::max);
                    let alpha = image.pixels[(y * 200 + x) * 4 + 3];
                    let near =
                        rects.iter().any(|r| px > r.0 + 14.0 && px < r.0 + r.2 - 14.0 && py > r.1 + r.3 && py < r.1 + r.3 + 6.0);
                    assert!(hole < 1.0 || alpha == 0, "{x} {y}");
                    assert!(!near || alpha > 20, "{x} {y}");
                }
            }
        }
    }

    fn halves() -> Image {
        let mut img = Image::new(64, 32);
        for (i, p) in img.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            p.copy_from_slice(if i % 64 < 32 { &[255, 0, 0, 255] } else { &[0, 0, 255, 255] });
        }
        img
    }

    #[test]
    fn blur_keeps_flat_colour_and_mixes_edges() {
        let mut flat = Image::filled(20, 10, [10, 120, 240, 255]);
        flat.blur(4);
        assert_eq!(flat, Image::filled(20, 10, [10, 120, 240, 255]));

        let mut img = halves();
        img.blur(3);
        let middle = img.at(32, 16);
        assert!(middle[0] > 90 && middle[2] > 90, "{middle:?}");
        assert_eq!(img.at(0, 0), [255, 0, 0, 255]);
    }

    #[test]
    fn shrink_averages() {
        let small = halves().shrink_to(2, 1);
        assert_eq!((small.at(0, 0), small.at(1, 0)), ([255, 0, 0, 255], [0, 0, 255, 255]));
        assert_eq!(halves().shrink_to(1, 1).at(0, 0), [128, 0, 128, 255]);
        assert_eq!(halves().shrink_to(500, 500), halves());
    }

    #[test]
    fn crop_repeats_the_edge() {
        let c = halves().crop(-2, -2, 4, 4);
        assert!(c.pixels.as_chunks::<4>().0.iter().all(|p| *p == [255, 0, 0, 255]));
        assert_eq!(halves().crop(62, 0, 5, 1).at(4, 0), [0, 0, 255, 255]);
    }

    #[test]
    fn frost_is_opaque_and_small() {
        let f = frost(&Image::filled(160, 80, [50, 60, 70, 0]), 40.0, 1.1);
        assert_eq!((f.width, f.height), (20, 10));
        assert!(f.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        assert_eq!(frost(&Image::filled(3, 3, [1, 2, 3, 255]), 40.0, 1.0).width, 1);
    }

    #[test]
    fn shadow_is_soft_and_has_a_hole() {
        let s = shadow(200, 120, &[(50.0, 30.0, 100.0, 40.0)], 20.0, 10.0, 30.0, [0.0, 0.0, 0.0, 0.5]);
        assert_eq!(s.at(100, 50)[3], 0); // under the glass
        let near = s.at(100, 73)[3];
        let far = s.at(100, 100)[3];
        assert!(near > far && far > 0, "{near} {far}");
        assert!(s.at(1, 1)[3] < 4);
        assert!(s.pixels.as_chunks::<4>().0.iter().all(|p| p[..3].iter().all(|c| *c <= p[3]))); // premultiplied
    }
}
