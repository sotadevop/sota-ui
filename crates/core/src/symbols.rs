//! Symbols and colours, taken from the approved mockup.

/// (name in the settings file, path). Drawn as white outlines on a 24 x 24 grid.
pub const GROUP_SYMBOLS: [(&str, &str); 12] = [
    (
        "work",
        "M4 8h16a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1zM9 8V6a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2M3 13h18",
    ),
    (
        "game",
        "M8 7h8a5 5 0 0 1 5 4.5l.5 4a2.7 2.7 0 0 1-5 1.7L15 15H9l-1.5 2.2a2.7 2.7 0 0 1-5-1.7l.5-4A5 5 0 0 1 8 7zM7 11h3M8.5 9.5v3M16 11h.01",
    ),
    ("star", "M12 3.5l2.6 5.4l5.9.8l-4.3 4.1l1 5.9L12 16.9l-5.2 2.8l1-5.9L3.5 9.7l5.9-.8z"),
    ("heart", "M12 20C5 15 3 11.5 3 8.5A4.5 4.5 0 0 1 12 7a4.5 4.5 0 0 1 9 1.5c0 3-2 6.5-9 11.5z"),
    ("music", "M9 18V6l10-2v12M9 18a2.5 2.5 0 1 1-5 0a2.5 2.5 0 0 1 5 0M19 16a2.5 2.5 0 1 1-5 0a2.5 2.5 0 0 1 5 0"),
    ("photos", "M5 4h14a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM4 16l5-5l4 4l3-3l4 4M15.5 8.5h.01"),
    ("code", "M8.5 7l-5 5l5 5M15.5 7l5 5l-5 5M13.5 5l-3 14"),
    ("chat", "M5 5h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-7l-5 3.5V17H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z"),
    ("video", "M4 6h11v12H4zM15 10.5l5-3v9l-5-3"),
    ("store", "M5 8h14l-1 12H6zM9 8V6a3 3 0 0 1 6 0v2"),
    ("web", "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M3 12h18M12 3c3 2.6 4 5.6 4 9s-1 6.4-4 9c-3-2.6-4-5.6-4-9s1-6.4 4-9"),
    ("settings", "M4 7h9M17 7h3M15 5v4M4 12h3M11 12h9M9 10v4M4 17h9M17 17h3M15 15v4"),
];

/// (name in the settings file, top colour, bottom colour)
pub const GROUP_COLORS: [(&str, u32, u32); 8] = [
    ("blue", 0x6cb6ff, 0x1a5fd6),
    ("teal", 0x4fdccb, 0x0b7f8d),
    ("green", 0x6fe09a, 0x12864a),
    ("yellow", 0xffd257, 0xc98508),
    ("orange", 0xffaa5e, 0xdd5a12),
    ("red", 0xff7d80, 0xc61f38),
    ("purple", 0xb794ff, 0x5b2ad0),
    ("graphite", 0x7d889c, 0x363e4d),
];

pub const WIFI: &str = "M3 9.5c5-4.6 13-4.6 18 0M6.5 13.5c3-2.8 8-2.8 11 0M10 17.3c1.2-1 2.8-1 4 0";
pub const CABLE: &str = "M4 5h16v11H4zM9 20h6M12 16v4";
pub const OFFLINE: &str = "M3 9.5c5-4.6 13-4.6 18 0M6.5 13.5c3-2.8 8-2.8 11 0M10 17.3c1.2-1 2.8-1 4 0M4 20L20 4";
pub const SPEAKER: &str = "M4 10v4h3.5L12 18V6L7.5 10z";
pub const SOUND_LOW: &str = "M15.5 9.5c1.3 1.4 1.3 3.6 0 5";
pub const SOUND_HIGH: &str = "M18 7c2.7 2.8 2.7 7.2 0 10";
pub const SOUND_OFF: &str = "M16 9.5l5 5M21 9.5l-5 5";
pub const BATTERY: &str =
    "M3.5 8h14A1.5 1.5 0 0 1 19 9.5v5a1.5 1.5 0 0 1-1.5 1.5h-14A1.5 1.5 0 0 1 2 14.5v-5A1.5 1.5 0 0 1 3.5 8zM22 11v2";
pub const BOLT: &str = "M11.5 8.5l-3 4h3.5l-3 4";
pub const SEARCH: &str = "M10.5 4a6.5 6.5 0 1 0 0 13a6.5 6.5 0 0 0 0-13M15.5 15.5L20.5 20.5";
pub const CHECK: &str = "M5 12.5l4.5 4.5L19 7.5";
/// Filled, on a 24 x 24 grid.
pub const PLAY: &str = "M8 5l11 7l-11 7z";
pub const PAUSE: &str = "M7 5h3.5v14H7zM13.5 5H17v14h-3.5z";
/// The little bars next to a playing song, on a 30 x 26 grid.
pub const EQUALIZER: &str = "M3 10v6M9 5v16M15 8v10M21 3v20M27 9v8";

/// Used by the test that checks that every path can be read.
pub const ALL_UI: [&str; 14] =
    [WIFI, CABLE, OFFLINE, SPEAKER, SOUND_LOW, SOUND_HIGH, SOUND_OFF, BATTERY, BOLT, SEARCH, CHECK, PLAY, PAUSE, EQUALIZER];

pub fn group_symbol(name: &str) -> &'static str {
    GROUP_SYMBOLS.iter().find(|s| s.0 == name).unwrap_or(&GROUP_SYMBOLS[0]).1
}

pub fn group_color(name: &str) -> (u32, u32) {
    let c = GROUP_COLORS.iter().find(|c| c.0 == name).unwrap_or(&GROUP_COLORS[0]);
    (c.1, c.2)
}
