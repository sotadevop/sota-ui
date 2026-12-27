//! Right-click menus: reading what Windows and other programs put into them, and where they go.

use crate::glass::Image;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Label {
    pub text: String,
    /// The keys that do the same, like "Ctrl+C".
    pub keys: String,
    /// The letter that picks this entry.
    pub letter: Option<char>,
}

/// Windows marks the letter with "&" and puts the keys behind a tab: `&Copy\tCtrl+C`.
pub fn label(raw: &str) -> Label {
    let (raw, keys) = raw.split_once('\t').unwrap_or((raw, ""));
    let mut out = Label { keys: keys.trim().into(), ..Default::default() };
    let mut rest = raw.chars().peekable();
    while let Some(c) = rest.next() {
        if c != '&' {
            out.text.push(c);
        } else if let Some(next) = rest.next() {
            if next != '&' {
                out.letter = out.letter.or_else(|| next.to_lowercase().next());
            }
            out.text.push(next);
        }
    }
    // Languages without Latin letters add the letter at the end: "コピー(C)".
    if let (Some(letter), Some(start)) = (out.letter, out.text.rfind('('))
        && out.text[start..].to_lowercase() == format!("({letter})")
    {
        out.text.truncate(start);
    }
    out.text = out.text.trim().into();
    out
}

/// Lines only belong between entries. `None` is a line.
pub fn tidy<T>(entries: Vec<Option<T>>) -> Vec<Option<T>> {
    let mut out: Vec<Option<T>> = Vec::new();
    for entry in entries {
        if entry.is_some() || out.last().is_some_and(Option::is_some) {
            out.push(entry);
        }
    }
    if out.last().is_some_and(Option::is_none) {
        out.pop();
    }
    out
}

/// What people do most with files. It gets a row of buttons at the top, in this order.
pub const QUICK: [&str; 5] = ["cut", "copy", "paste", "rename", "delete"];

/// Rarely used, so it goes into a menu of its own. The names are the same in every language.
pub fn is_rare(verb: &str) -> bool {
    const RARE: [&str; 17] = [
        "link",
        "copyaspath",
        "pintohome",
        "pintohomefile",
        "unpinfromhome",
        "pintostartscreen",
        "taskbarpin",
        "taskbarunpin",
        "startpin",
        "startunpin",
        "previousversions",
        "runasuser",
        "opencontaining",
        "windows.modernshare",
        "windows.share",
        "pastelink",
        "troubleshoot",
    ];
    RARE.contains(&verb.to_lowercase().as_str())
}

/// The upper left corner of a menu. `beside` is the left and right edge of the menu it belongs
/// to. All in real pixels; `screen` is left, top, right, bottom.
pub fn place(at: (i32, i32), size: (i32, i32), beside: Option<(i32, i32)>, screen: (i32, i32, i32, i32)) -> (i32, i32) {
    let (left, top, right, bottom) = screen;
    let x = match beside {
        Some((_, end)) if end + size.0 <= right => end,
        Some((start, _)) if start - size.0 >= left => start - size.0,
        Some((_, end)) => end,
        None if at.0 + size.0 <= right => at.0,
        // Near the right edge the menu opens to the left of the mouse.
        None => at.0 - size.0,
    };
    let up = beside.is_none() && at.1 + size.1 > bottom && at.1 - size.1 >= top;
    let y = if up { at.1 - size.1 } else { at.1 };
    (x.min(right - size.0).max(left), y.min(bottom - size.1).max(top))
}

/// Many programs still bring black symbols that nobody can see on dark glass. Those become white.
pub fn readable(icon: &mut Image) {
    let (mut brightest, mut most_colour, mut solid) = (0, 0, 0);
    for p in icon.pixels.as_chunks::<4>().0.iter().filter(|p| p[3] > 60) {
        let plain = [p[0], p[1], p[2]].map(|c| (c as u32 * 255 / p[3] as u32).min(255));
        let (low, high) = (plain[0].min(plain[1]).min(plain[2]), plain[0].max(plain[1]).max(plain[2]));
        brightest = brightest.max(high);
        most_colour = most_colour.max(high - low);
        solid += 1;
    }
    if solid > 0 && brightest < 110 && most_colour < 30 {
        for p in icon.pixels.as_chunks_mut::<4>().0.iter_mut() {
            // White, multiplied by alpha.
            *p = [p[3]; 4];
        }
    }
}

/// Something was drawn twice, on black and on white. The difference says how see-through it is.
pub fn cut_out(on_black: &Image, on_white: &Image) -> Image {
    let mut out = on_black.clone();
    let white = on_white.pixels.as_chunks::<4>().0;
    for (p, w) in out.pixels.as_chunks_mut::<4>().0.iter_mut().zip(white) {
        let through = (0..3).map(|c| w[c].saturating_sub(p[c])).max().unwrap_or(0);
        p[3] = 255 - through;
        (0..3).for_each(|c| p[c] = p[c].min(p[3]));
    }
    out
}

/// Only the square with something in it. `None` if there is nothing.
pub fn crop(image: &Image) -> Option<Image> {
    let used = |x: usize, y: usize| image.at(x, y)[3] > 24;
    let columns: Vec<usize> = (0..image.width).filter(|x| (0..image.height).any(|y| used(*x, y))).collect();
    let rows: Vec<usize> = (0..image.height).filter(|y| (0..image.width).any(|x| used(x, *y))).collect();
    let (left, right) = (*columns.first()?, columns.last()? + 1);
    let (top, bottom) = (*rows.first()?, rows.last()? + 1);
    let size = (right - left).max(bottom - top).max(14);
    let mut out = Image::new(size, size);
    let (dx, dy) = ((size - (right - left)) / 2, (size - (bottom - top)) / 2);
    for y in top..bottom {
        for x in left..right {
            let to = ((y - top + dy) * size + x - left + dx) * 4;
            out.pixels[to..to + 4].copy_from_slice(&image.at(x, y));
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        let l = label("&Copy\tCtrl+C");
        assert_eq!((l.text.as_str(), l.keys.as_str(), l.letter), ("Copy", "Ctrl+C", Some('c')));
        assert_eq!(label("Black && &White").text, "Black & White");
        assert_eq!(label("Black && &White").letter, Some('w'));
        let l = label("コピー(&C)");
        assert_eq!((l.text.as_str(), l.letter), ("コピー", Some('c')));
        assert_eq!(label("Program (x86)").text, "Program (x86)");
        assert_eq!(label("&").text, "");
    }

    #[test]
    fn lines_only_between_entries() {
        let menu = tidy(vec![None, Some(1), None, None, Some(2), None]);
        assert_eq!(menu, [Some(1), None, Some(2)]);
        assert!(tidy::<u8>(vec![None, None]).is_empty());
    }

    #[test]
    fn places() {
        let screen = (0, 0, 1000, 800);
        assert_eq!(place((100, 100), (200, 300), None, screen), (100, 100));
        assert_eq!(place((950, 700), (200, 300), None, screen), (750, 400));
        // Too tall for either side: as low as it fits.
        assert_eq!(place((100, 500), (200, 700), None, screen), (100, 100));
        assert_eq!(place((0, 100), (200, 300), Some((100, 300)), screen), (300, 100));
        assert_eq!(place((0, 700), (200, 300), Some((700, 900)), screen), (500, 500));
    }

    #[test]
    fn black_symbols_become_white() {
        let mut black = Image::filled(2, 2, [10, 10, 10, 200]);
        readable(&mut black);
        assert_eq!(black.at(0, 0), [200; 4]);
        let mut blue = Image::filled(2, 2, [200, 60, 10, 255]);
        readable(&mut blue);
        assert_eq!(blue.at(0, 0), [200, 60, 10, 255]);
    }

    #[test]
    fn cropping() {
        assert!(crop(&Image::new(40, 20)).is_none());
        let mut image = Image::new(40, 20);
        for y in 2..18 {
            for x in 24..40 {
                image.pixels[(y * 40 + x) * 4 + 3] = 255;
            }
        }
        let out = crop(&image).unwrap();
        assert_eq!((out.width, out.height, out.at(0, 0)[3], out.at(15, 15)[3]), (16, 16, 255, 255));
    }

    #[test]
    fn cutting_out() {
        // Left: nothing drawn. Right: solid red.
        let black = Image::from_pixels(2, 1, vec![0, 0, 0, 0, 0, 0, 255, 0]).unwrap();
        let white = Image::from_pixels(2, 1, vec![255, 255, 255, 0, 0, 0, 255, 0]).unwrap();
        let out = cut_out(&black, &white);
        assert_eq!(out.at(0, 0), [0, 0, 0, 0]);
        assert_eq!(out.at(1, 0), [0, 0, 255, 255]);
    }
}
