//! What a file preview needs to know that has nothing to do with Windows: whether a file is
//! text, its lines, and sizes in words.

/// Turns the start of a file into lines, or says that it is not text. `whole` is false when the
/// file goes on after `data`.
pub fn lines(data: &[u8], whole: bool) -> Option<Vec<String>> {
    let text = match data {
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => {
            let data = data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(data);
            if data.contains(&0) {
                return None;
            }
            match std::str::from_utf8(data) {
                Ok(text) => text.to_string(),
                // Cut in the middle of a letter.
                Err(e) if !whole && e.error_len().is_none() => String::from_utf8_lossy(&data[..e.valid_up_to()]).into_owned(),
                // Old Western European files: every byte is one letter. Anything with many
                // control characters is something else.
                Err(_) => {
                    let odd = data.iter().filter(|b| **b < 32 && !matches!(**b, b'\t' | b'\r' | b'\n' | 12)).count();
                    if odd * 100 > data.len() {
                        return None;
                    }
                    data.iter().map(|b| *b as char).collect()
                }
            }
        }
    };
    // Very long lines would only slow down drawing.
    let clean = |l: &str| l.trim_end().replace('\t', "    ").chars().filter(|c| !c.is_control()).take(400).collect();
    Some(text.lines().map(clean).collect())
}

fn utf16(data: &[u8], read: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = data.chunks_exact(2).map(|c| read([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units)
}

/// "820 bytes", "3.4 MB". Counts in steps of 1024, like Windows.
pub fn size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} bytes");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1023.5 && unit < 4 {
        value /= 1024.0;
        unit += 1;
    }
    let name = ["bytes", "KB", "MB", "GB", "TB"][unit];
    if value < 9.95 { format!("{value:.1} {name}") } else { format!("{value:.0} {name}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_files() {
        assert_eq!(lines(b"one\r\n\ttwo\n", true).unwrap(), ["one", "    two"]);
        assert_eq!(lines("Grüße".as_bytes(), true).unwrap(), ["Grüße"]);
        assert_eq!(lines(b"\xef\xbb\xbfhi", true).unwrap(), ["hi"]);
        assert_eq!(lines(b"\xff\xfeh\0i\0", true).unwrap(), ["hi"]);
        assert_eq!(lines(b"\xfe\xff\0h\0i", true).unwrap(), ["hi"]);
        assert_eq!(lines(b"caf\xe9 au lait", true).unwrap(), ["café au lait"]);
        assert_eq!(lines(b"", true).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn cut_letters_do_no_harm() {
        let text = "aé".as_bytes();
        assert_eq!(lines(&text[..2], false).unwrap(), ["a"]);
    }

    #[test]
    fn other_files() {
        assert_eq!(lines(b"PK\x03\x04\0\0\x08", true), None);
        assert_eq!(lines(&[1, 2, 3, 200, 5, 6, 255], true), None);
    }

    #[test]
    fn sizes() {
        assert_eq!(size(0), "0 bytes");
        assert_eq!(size(1023), "1023 bytes");
        assert_eq!(size(1536), "1.5 KB");
        assert_eq!(size(20 * 1024 * 1024), "20 MB");
        assert_eq!(size(1024 * 1024 - 1), "1.0 MB");
    }
}
