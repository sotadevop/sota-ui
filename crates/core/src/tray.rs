//! Reads the message an app sends when it adds, changes or removes its icon in the notification
//! area (`Shell_NotifyIcon`).
//!
//! The numbers come from other programs, so nothing in here may trust them: every read checks
//! that the message is long enough.

/// The start of every such message.
const SIGNATURE: u32 = 0x3475_3423;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Add,
    Change,
    Remove,
    /// The app says which version of the rules it follows.
    Version,
}

/// Which icon is meant: usually a window and a number, sometimes a unique id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Key {
    pub window: u32,
    pub number: u32,
    pub guid: Option<[u8; 16]>,
}

impl Key {
    pub fn matches(&self, other: &Self) -> bool {
        match (self.guid, other.guid) {
            (Some(a), Some(b)) => a == b,
            _ => self.window == other.window && self.number == other.number,
        }
    }
}

/// `None` means: stays as it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub kind: Kind,
    pub key: Key,
    /// The message the app wants to get when its icon is clicked.
    pub callback: Option<u32>,
    pub icon: Option<u32>,
    pub tip: Option<String>,
    pub hidden: Option<bool>,
    pub version: u32,
}

pub fn read(data: &[u8]) -> Option<Order> {
    let number = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    if number(0)? != SIGNATURE {
        return None;
    }
    let kind = match number(4)? {
        0 => Kind::Add,
        1 => Kind::Change,
        2 => Kind::Remove,
        4 => Kind::Version,
        _ => return None,
    };
    // From here on it is a NOTIFYICONDATAW in which windows and icons are 32 bits wide.
    let data = &data[8..];
    let number = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let has = |flag: u32| number(12).is_some_and(|f| f & flag != 0);
    let guid = if has(0x20) { data.get(936..952).and_then(|g| g.try_into().ok()) } else { None };
    let tip = || {
        let letters = data.get(24..280)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]));
        Some(String::from_utf16_lossy(&letters.take_while(|c| *c != 0).collect::<Vec<_>>()))
    };
    Some(Order {
        kind,
        key: Key { window: number(4)?, number: number(8)?, guid },
        callback: if has(1) { number(16) } else { None },
        icon: if has(2) { number(20) } else { None },
        tip: if has(4) { tip() } else { None },
        hidden: if has(8) && number(284)? & 1 != 0 { Some(number(280)? & 1 != 0) } else { None },
        version: number(800).unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(kind: u32, flags: u32) -> Vec<u8> {
        let mut out = vec![0; 8 + 956];
        let mut put = |at: usize, value: u32| out[at..at + 4].copy_from_slice(&value.to_le_bytes());
        put(0, SIGNATURE);
        put(4, kind);
        for (at, value) in [(0, 956), (4, 0x1234), (8, 7), (12, flags), (16, 0x8001), (20, 99), (280, 1), (284, 1), (800, 4)] {
            put(8 + at, value);
        }
        for (i, c) in "Música".encode_utf16().enumerate() {
            out[32 + 2 * i..34 + 2 * i].copy_from_slice(&c.to_le_bytes());
        }
        out[8 + 936] = 5;
        out
    }

    #[test]
    fn reads_everything() {
        let o = read(&message(0, 0x2f)).unwrap();
        assert_eq!((o.kind, o.key.window, o.key.number), (Kind::Add, 0x1234, 7));
        assert_eq!((o.callback, o.icon, o.tip.as_deref(), o.hidden), (Some(0x8001), Some(99), Some("Música"), Some(true)));
        assert_eq!(o.key.guid.unwrap()[0], 5);
        assert_eq!(o.version, 4);
    }

    #[test]
    fn leaves_out_what_the_app_did_not_set() {
        let o = read(&message(1, 0)).unwrap();
        assert_eq!((o.callback, o.icon, o.tip, o.hidden, o.key.guid), (None, None, None, None, None));
    }

    #[test]
    fn never_reads_too_far() {
        let whole = message(0, 0x2f);
        for n in 0..whole.len() {
            let _ = read(&whole[..n]);
        }
        assert_eq!(read(&whole[..12]), None);
        assert_eq!(read(b"something else entirely"), None);
        assert_eq!(read(&message(9, 0)), None);
    }

    #[test]
    fn same_icon() {
        let a = Key { window: 1, number: 2, guid: None };
        let b = Key { window: 9, number: 9, guid: Some([1; 16]) };
        assert!(a.matches(&a) && !a.matches(&b));
        assert!(b.matches(&Key { window: 3, number: 3, guid: Some([1; 16]) }));
    }
}
