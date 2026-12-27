//! Reads the path format of SVG files ("M4 10v4h3.5..."), so symbols can be plain text in the
//! code and stay sharp at every size.

use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Move(f32, f32),
    Line(f32, f32),
    /// Two control points and the end point.
    Curve([f32; 6]),
    Close,
}

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn skip_space(&mut self) {
        while self.text.get(self.at).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') {
            self.at += 1;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip_space();
        let c = *self.text.get(self.at)?;
        c.is_ascii_alphabetic().then(|| {
            self.at += 1;
            c
        })
    }

    fn done(&mut self) -> bool {
        self.skip_space();
        self.at >= self.text.len()
    }

    fn number(&mut self) -> Option<f32> {
        self.skip_space();
        let start = self.at;
        let mut dot = false;
        while let Some(&c) = self.text.get(self.at) {
            match c {
                b'0'..=b'9' => {}
                b'-' | b'+' if self.at == start => {}
                b'.' if !dot => dot = true,
                _ => break,
            }
            self.at += 1;
        }
        std::str::from_utf8(&self.text[start..self.at]).ok()?.parse().ok()
    }

    /// The two switches of an arc are one digit each and may stick to the next number.
    fn flag(&mut self) -> Option<bool> {
        self.skip_space();
        let c = *self.text.get(self.at)?;
        self.at += 1;
        match c {
            b'0' => Some(false),
            b'1' => Some(true),
            _ => None,
        }
    }
}

/// Returns `None` if the text is not a path this reader understands.
pub fn parse(path: &str) -> Option<Vec<Step>> {
    let mut r = Reader { text: path.as_bytes(), at: 0 };
    let mut out = Vec::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let (mut start_x, mut start_y) = (0.0, 0.0);
    let mut command = 0u8;
    while !r.done() {
        match r.command() {
            Some(c) => command = c,
            // More numbers after a move are lines; after anything else the command repeats.
            None if command == b'M' => command = b'L',
            None if command == b'm' => command = b'l',
            None if command == 0 || command.eq_ignore_ascii_case(&b'z') => return None,
            None => {}
        }
        let (bx, by) = if command.is_ascii_lowercase() { (x, y) } else { (0.0, 0.0) };
        match command.to_ascii_uppercase() {
            b'M' => {
                (x, y) = (bx + r.number()?, by + r.number()?);
                (start_x, start_y) = (x, y);
                out.push(Step::Move(x, y));
            }
            b'L' => {
                (x, y) = (bx + r.number()?, by + r.number()?);
                out.push(Step::Line(x, y));
            }
            b'H' => {
                x = bx + r.number()?;
                out.push(Step::Line(x, y));
            }
            b'V' => {
                y = by + r.number()?;
                out.push(Step::Line(x, y));
            }
            b'C' | b'S' => {
                let mut c = [0.0; 6];
                // "S" leaves out the first control point: it mirrors the last curve's second one.
                let given = if command.eq_ignore_ascii_case(&b'C') { 0 } else { 2 };
                if given == 2 {
                    (c[0], c[1]) = match out.last() {
                        Some(Step::Curve(before)) => (2.0 * x - before[2], 2.0 * y - before[3]),
                        _ => (x, y),
                    };
                }
                for (i, v) in c.iter_mut().enumerate().skip(given) {
                    *v = r.number()? + if i % 2 == 0 { bx } else { by };
                }
                (x, y) = (c[4], c[5]);
                out.push(Step::Curve(c));
            }
            b'A' => {
                let (rx, ry, turn) = (r.number()?, r.number()?, r.number()?);
                let (large, sweep) = (r.flag()?, r.flag()?);
                let end = (bx + r.number()?, by + r.number()?);
                arc((x, y), end, rx, ry, turn, large, sweep, &mut out);
                (x, y) = end;
            }
            b'Z' => {
                (x, y) = (start_x, start_y);
                out.push(Step::Close);
            }
            _ => return None,
        }
    }
    Some(out)
}

/// Turns an arc into curves, following the notes in the SVG standard (appendix B.2.4).
#[allow(clippy::too_many_arguments)]
fn arc(from: (f32, f32), to: (f32, f32), rx: f32, ry: f32, turn: f32, large: bool, sweep: bool, out: &mut Vec<Step>) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if from == to {
        return;
    }
    if rx == 0.0 || ry == 0.0 {
        out.push(Step::Line(to.0, to.1));
        return;
    }
    let (sin, cos) = turn.to_radians().sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x1, y1) = (cos * dx + sin * dy, cos * dy - sin * dx);
    // Too small to reach the end point: grow until it just fits.
    let fit = (x1 / rx).powi(2) + (y1 / ry).powi(2);
    if fit > 1.0 {
        rx *= fit.sqrt();
        ry *= fit.sqrt();
    }
    let below = (rx * y1).powi(2) + (ry * x1).powi(2);
    let mut k = ((((rx * ry).powi(2) - below) / below).max(0.0)).sqrt();
    if large == sweep {
        k = -k;
    }
    let (cx1, cy1) = (k * rx * y1 / ry, -k * ry * x1 / rx);
    let cx = cos * cx1 - sin * cy1 + (from.0 + to.0) / 2.0;
    let cy = sin * cx1 + cos * cy1 + (from.1 + to.1) / 2.0;
    let begin = ((y1 - cy1) / ry).atan2((x1 - cx1) / rx);
    let mut sweep_by = ((-y1 - cy1) / ry).atan2((-x1 - cx1) / rx) - begin;
    if sweep && sweep_by < 0.0 {
        sweep_by += 2.0 * PI;
    } else if !sweep && sweep_by > 0.0 {
        sweep_by -= 2.0 * PI;
    }
    // A curve can follow a quarter circle very closely, but not much more.
    let parts = (sweep_by.abs() / (PI / 2.0) - 0.001).ceil().max(1.0) as usize;
    let step = sweep_by / parts as f32;
    let handle = 4.0 / 3.0 * (step / 4.0).tan();
    let point = |px: f32, py: f32| (cx + cos * rx * px - sin * ry * py, cy + sin * rx * px + cos * ry * py);
    for i in 0..parts {
        let (s0, c0) = (begin + step * i as f32).sin_cos();
        let (s1, c1) = (begin + step * (i + 1) as f32).sin_cos();
        let a = point(c0 - handle * s0, s0 + handle * c0);
        let b = point(c1 + handle * s1, s1 - handle * c1);
        let end = if i + 1 == parts { to } else { point(c1, s1) };
        out.push(Step::Curve([a.0, a.1, b.0, b.1, end.0, end.1]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines() {
        assert_eq!(
            parse("M4 10v4h3.5L12 18z l1-1").unwrap(),
            vec![
                Step::Move(4.0, 10.0),
                Step::Line(4.0, 14.0),
                Step::Line(7.5, 14.0),
                Step::Line(12.0, 18.0),
                Step::Close,
                Step::Line(5.0, 9.0),
            ]
        );
        // Numbers may stick together, and a repeated move draws lines.
        assert_eq!(parse("m1.5.5 1 1").unwrap(), vec![Step::Move(1.5, 0.5), Step::Line(2.5, 1.5)]);
    }

    #[test]
    fn smooth_curves_mirror_the_last_one() {
        let steps = parse("M0 0c1 2 3 4 5 5s6 7 8 9").unwrap();
        assert_eq!(steps[2], Step::Curve([7.0, 6.0, 11.0, 12.0, 13.0, 14.0]));
    }

    #[test]
    fn half_circle() {
        let steps = parse("M0 0a5 5 0 0 1 10 0").unwrap();
        assert_eq!(steps.len(), 3);
        let Step::Curve(first) = steps[1] else { panic!() };
        assert!((first[4] - 5.0).abs() < 0.001 && (first[5] + 5.0).abs() < 0.001, "{first:?}");
        let Step::Curve(last) = steps[2] else { panic!() };
        assert_eq!((last[4], last[5]), (10.0, 0.0));
        let Step::Curve(other_way) = parse("M0 0a5 5 0 0 0 10 0").unwrap()[1] else { panic!() };
        assert!((other_way[5] - 5.0).abs() < 0.001);
        assert_eq!(parse("M0 0a5 5 0 0110 0").unwrap(), steps); // flags without spaces
    }

    #[test]
    fn rejects_nonsense() {
        for bad in ["M", "M1", "5 5", "Mx y", "M0 0q1 1 2 2", "M0 0z5"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(parse(""), Some(vec![]));
    }

    #[test]
    fn every_symbol_is_readable() {
        use crate::symbols;
        for (name, path) in symbols::GROUP_SYMBOLS {
            assert!(parse(path).is_some_and(|p| p.len() > 1), "{name}");
        }
        for path in symbols::ALL_UI {
            assert!(parse(path).is_some_and(|p| p.len() > 1), "{path}");
        }
    }
}
