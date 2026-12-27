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
pub const GROUP_COLORS: [(&str, u32, u32); 10] = [
    ("blue", 0x6cb6ff, 0x1a5fd6),
    ("teal", 0x4fdccb, 0x0b7f8d),
    ("green", 0x6fe09a, 0x12864a),
    ("yellow", 0xffd257, 0xc98508),
    ("orange", 0xffaa5e, 0xdd5a12),
    ("red", 0xff7d80, 0xc61f38),
    ("pink", 0xff86cf, 0xc2187e),
    ("purple", 0xb794ff, 0x5b2ad0),
    ("graphite", 0x7d889c, 0x363e4d),
    ("night", 0x3a4460, 0x10141f),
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

pub const POWER: &str = "M12 3v8M7.5 6.2a7.5 7.5 0 1 0 9 0";
pub const BLUETOOTH: &str = "M7 7.5l10 9L12 21V3l5 4.5l-10 9";
pub const MOON: &str = "M19.5 14A8 8 0 0 1 10 4.5a8 8 0 1 0 9.5 9.5z";
pub const SUN: &str = "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M5.3 18.7l1.4-1.4M17.3 6.7l1.4-1.4";
pub const CONTRAST: &str = "M12 3.5a8.5 8.5 0 1 0 0 17a8.5 8.5 0 0 0 0-17zM12 3.5v17M15 5v14M18 6.8v10.4";
pub const LEFT: &str = "M14.5 5.5L8 12l6.5 6.5";
pub const RIGHT: &str = "M9.5 5.5L16 12l-6.5 6.5";
pub const PLUS: &str = "M12 5v14M5 12h14";
pub const CROSS: &str = "M6 6l12 12M18 6L6 18";
pub const LOCK: &str = "M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3";
pub const TIMER: &str = "M12 6a7.5 7.5 0 1 0 0 15a7.5 7.5 0 0 0 0-15M12 10v4M9.5 2.8h5";
pub const MICROPHONE: &str = "M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3zM5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21";
pub const CAMERA: &str = "M4 7h10v10H4zM14 10.5l6-3v9l-6-3";
pub const SUM: &str = "M5 9h14M5 15h14";
pub const BELL: &str = "M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15zM10 21h4";
pub const NEXT: &str = "M6 5l9 7l-9 7zM16 5h2.5v14H16z";
pub const PREVIOUS: &str = "M18 5l-9 7l9 7zM5.5 5H8v14H5.5z";
pub const FOLDER: &str =
    "M3 7a1.5 1.5 0 0 1 1.5-1.5H9l2 2.5h8.5A1.5 1.5 0 0 1 21 9.5v8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5z";
pub const UP: &str = "M12 20V5M5.5 11.5L12 5l6.5 6.5";

pub const CONTROLS: &str =
    "M8.5 5h7a3 3 0 0 1 0 6h-7a3 3 0 0 1 0-6zM8.5 13h7a3 3 0 0 1 0 6h-7a3 3 0 0 1 0-6zM15.5 8h.01M8.5 16h.01";
pub const PENCIL: &str = "M4 20l1-4.5L16 4.5l3.5 3.5L8.5 19zM13.5 7l3.5 3.5";
pub const CUP: &str = "M5 9h11v6a4 4 0 0 1-4 4H9a4 4 0 0 1-4-4zM16 10.5h1.5a2.3 2.3 0 0 1 0 5H16M8 3v3M12.5 3v3";
pub const SHOT: &str =
    "M4 8V5a1 1 0 0 1 1-1h3M16 4h3a1 1 0 0 1 1 1v3M20 16v3a1 1 0 0 1-1 1h-3M8 20H5a1 1 0 0 1-1-1v-3M9 9h6v6H9z";
pub const SCREENS: &str = "M3 5h13v9H3zM8 18h13V9M7 18h5";
pub const HOTSPOT: &str = "M12 13h.01M8.5 16.5a5 5 0 1 1 7 0M6 19a8.5 8.5 0 1 1 12 0M12 13v7";
pub const SHIELD: &str = "M12 3l7.5 3v5.5c0 4.5-3 7.8-7.5 9.5c-4.5-1.7-7.5-5-7.5-9.5V6zM8.8 12l2.3 2.3l4.2-4.6";
pub const LEAF: &str = "M5 19C4 10 9 5 20 4.500C20.500 14 15 19.500 8 17.500M4.500 20.500C7 15 10 12 14.500 10";
pub const GAUGE: &str = "M4 17.500a8.500 8.500 0 1 1 16 0M12 15l4-5.500M7 17.500h10";
pub const EXPAND: &str = "M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7";
pub const SHRINK: &str = "M20 10h-6V4M14 10l6.5-6.5M4 14h6v6M10 14l-6.5 6.5";

pub const CUT: &str = "M8 5l8.5 11M16 5L7.5 16M6 15.500a2.500 2.500 0 1 0 0 5a2.500 2.500 0 0 0 0-5M18 15.500a2.500 2.500 0 1 0 0 5a2.500 2.500 0 0 0 0-5";
pub const COPY: &str = "M9 8.500h10V20H9zM15 8.500V4H5v12h4";
pub const PASTE: &str = "M9 5.500H6V20h12V5.500h-3M9 4h6v3.500H9z";
pub const TRASH: &str = "M4.500 7h15M9.500 7V4.500h5V7M6.500 7l1 13h9l1-13M10.500 11v5M13.500 11v5";
pub const REFRESH: &str = "M19 12a7 7 0 1 1-2.2-5.1M19.5 4v4h-4";
pub const OPEN: &str = "M13 4.500h6.500V11M19.500 4.500L11 13M17 14v5.500H4.500V7H10";
pub const INFO: &str = "M12 3.500a8.500 8.500 0 1 0 0 17a8.500 8.500 0 0 0 0-17M12 11v5.500M12 7.500h.01";
pub const MORE: &str = "M6 12h.01M12 12h.01M18 12h.01";
pub const PRINT: &str = "M7 9V4h10v5M7 17H4.500V9h15v8H17M7 14h10v6H7z";
pub const UNDO: &str = "M8.500 5L4 9.500L8.500 14M4 9.500h10a5.250 5.250 0 0 1 0 10.500H9";
pub const TERMINAL: &str = "M4 5h16v14H4zM7.500 9l3 3l-3 3M12.500 15h4";
pub const BRUSH: &str =
    "M19.500 4.500L10 13.500l1.500 1.500L20.500 5.500zM9 14.500a3 3 0 0 0-3 3c0 1.500-1 2.500-2 2.500c3 1 7.500.5 7.500-3.500z";
pub const GRID: &str = "M5 5h5.5v5.5H5zM13.5 5H19v5.5h-5.5zM5 13.5h5.5V19H5zM13.5 13.5H19V19h-5.5z";
pub const SORT: &str = "M8 5v14M4.500 15.500L8 19l3.500-3.500M14 7h6M14 12h4.500M14 17h3";

/// Used by the test that checks that every path can be read.
pub const ALL_UI: [&str; 58] = [
    WIFI, CABLE, OFFLINE, SPEAKER, SOUND_LOW, SOUND_HIGH, SOUND_OFF, BATTERY, BOLT, SEARCH, CHECK, PLAY, PAUSE, EQUALIZER, POWER,
    BLUETOOTH, MOON, SUN, CONTRAST, LEFT, RIGHT, PLUS, CROSS, LOCK, TIMER, MICROPHONE, CAMERA, SUM, BELL, NEXT, PREVIOUS, FOLDER,
    UP, CONTROLS, PENCIL, CUP, SHOT, SCREENS, HOTSPOT, SHIELD, LEAF, GAUGE, EXPAND, SHRINK, CUT, COPY, PASTE, TRASH, REFRESH,
    OPEN, INFO, MORE, PRINT, UNDO, TERMINAL, BRUSH, GRID, SORT,
];

pub fn group_symbol(name: &str) -> &'static str {
    GROUP_SYMBOLS.iter().find(|s| s.0 == name).unwrap_or(&GROUP_SYMBOLS[0]).1
}

pub fn group_color(name: &str) -> (u32, u32) {
    let c = GROUP_COLORS.iter().find(|c| c.0 == name).unwrap_or(&GROUP_COLORS[0]);
    (c.1, c.2)
}
