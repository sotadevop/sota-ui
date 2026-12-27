//! Finding things by name, and small sums, for the search.

/// How well `name` fits what was typed: higher is better, `None` means not at all.
/// Both have to be in lower case.
pub fn score(name: &str, typed: &str) -> Option<u32> {
    let typed = typed.trim();
    if typed.is_empty() {
        return None;
    }
    // Shorter names win when everything else is equal: "Notes" before "Notes from last year".
    let short = 60 - name.chars().count().min(60) as u32;
    if name == typed {
        return Some(1000);
    }
    if name.starts_with(typed) {
        return Some(800 + short);
    }
    let starts: Vec<usize> = word_starts(name).collect();
    if starts.iter().any(|i| name[*i..].starts_with(typed)) {
        return Some(600 + short);
    }
    // "vsc" finds "Visual Studio Code".
    let initials: String = starts.iter().filter_map(|i| name[*i..].chars().next()).collect();
    if typed.chars().count() > 1 && initials.starts_with(typed) {
        return Some(500 + short);
    }
    // "studio code" and "code vis": every typed word starts a word of the name.
    let mut words = typed.split_whitespace();
    if typed.contains(' ') && words.all(|w| starts.iter().any(|i| name[*i..].starts_with(w))) {
        return Some(400 + short);
    }
    if typed.chars().count() > 1 && name.contains(typed) {
        return Some(200 + short);
    }
    None
}

fn word_starts(name: &str) -> impl Iterator<Item = usize> + '_ {
    let mut before = ' ';
    name.char_indices().filter_map(move |(i, c)| {
        let starts = c.is_alphanumeric() && !before.is_alphanumeric();
        before = c;
        starts.then_some(i)
    })
}

/// Works out `12*7+3` or `(2+3)^2`. `None` when it is not a sum.
pub fn calculate(text: &str) -> Option<f64> {
    let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let clean = clean.replace(',', ".").replace(['x', '×'], "*").replace('÷', "/");
    let has_digit = clean.chars().any(|c| c.is_ascii_digit());
    // A plain number or a date like 27.12 is not a sum; there has to be something to work out.
    if clean.len() > 200 || !has_digit || !clean.get(1..)?.contains(['+', '-', '*', '/', '^', '%']) {
        return None;
    }
    let mut p = Parser { text: clean.as_bytes(), at: 0, depth: 0 };
    let value = p.sum()?;
    (p.at == p.text.len() && value.is_finite()).then_some(value)
}

/// Writes a result without the tiny errors of computer numbers: 0.3, not 0.30000000000000004.
pub fn number(value: f64) -> String {
    if value.abs() >= 1e15 || (value != 0.0 && value.abs() < 1e-9) {
        return format!("{value:e}");
    }
    let text = format!("{value:.10}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

struct Parser<'a> {
    text: &'a [u8],
    at: usize,
    depth: usize,
}

impl Parser<'_> {
    fn next_is(&mut self, wanted: u8) -> bool {
        let yes = self.text.get(self.at) == Some(&wanted);
        self.at += yes as usize;
        yes
    }

    fn sum(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        loop {
            if self.next_is(b'+') {
                value += self.product()?;
            } else if self.next_is(b'-') {
                value -= self.product()?;
            } else {
                return Some(value);
            }
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.signed()?;
        loop {
            if self.next_is(b'*') {
                value *= self.signed()?;
            } else if self.next_is(b'/') {
                value /= self.signed()?;
            } else {
                return Some(value);
            }
        }
    }

    fn signed(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 100 {
            return None;
        }
        let value = if self.next_is(b'-') { -self.signed()? } else { self.power()? };
        self.depth -= 1;
        Some(value)
    }

    fn power(&mut self) -> Option<f64> {
        let mut base = self.single()?;
        while self.next_is(b'%') {
            base /= 100.0;
        }
        if self.next_is(b'^') { Some(base.powf(self.signed()?)) } else { Some(base) }
    }

    fn single(&mut self) -> Option<f64> {
        if self.next_is(b'(') {
            let value = self.sum()?;
            return self.next_is(b')').then_some(value);
        }
        let start = self.at;
        while self.text.get(self.at).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
            self.at += 1;
        }
        std::str::from_utf8(&self.text[start..self.at]).ok()?.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn better_matches_come_first() {
        let names = ["visual studio code", "notes", "code", "notepad", "unicode table", "my code notes"];
        let best = |typed: &str| {
            let mut found: Vec<_> = names.iter().filter_map(|n| Some((score(n, typed)?, *n))).collect();
            found.sort_by(|a, b| b.cmp(a));
            found.into_iter().map(|f| f.1).collect::<Vec<_>>()
        };
        assert_eq!(best("code"), ["code", "my code notes", "visual studio code", "unicode table"]);
        assert_eq!(best("vsc"), ["visual studio code"]);
        assert_eq!(best("note")[..2], ["notes", "notepad"]);
        assert_eq!(best("code vis"), ["visual studio code"]);
        assert!(best("").is_empty() && best("zzz").is_empty());
        assert!(score("größe öl", "öl").is_some());
    }

    #[test]
    fn sums() {
        let is = |text: &str, result: &str| assert_eq!(calculate(text).map(number).as_deref(), Some(result), "{text}");
        is("12*7+3", "87");
        is("0.1+0.2", "0.3");
        is("2 + 3 * (4 - 1)", "11");
        is("-2^2", "-4");
        is("1,5x2", "3");
        is("200*19%", "38");
        is("10/4", "2.5");
        for no in ["", "12", "27.12", "-5", "a+b", "1+", "(1+2", "1/0", "c++", "2024-", "é+1"] {
            assert_eq!(calculate(no), None, "{no}");
        }
        assert_eq!(calculate(&"(".repeat(150)), None);
        assert_eq!(calculate(&format!("1+{}1", "-".repeat(190))), None);
    }
}
