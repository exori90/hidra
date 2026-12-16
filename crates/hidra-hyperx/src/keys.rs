//! Which key each light belongs to, by the light's number; "" for lights that are
//! no key of ours. From `orgb`.

/// 126 lights.
pub const ORIGINS: &[&str] = &[
    "Esc", "`", "Tab", "Caps Lock", "Left Shift", "Left Ctrl", "< >", "1", "Q", "A", "Z", "Left Win", "F1", "2", "W", "S", "X", "Left Alt", "F2", "3",
    "E", "D", "C", "", "F3", "4", "R", "F", "V", "", "F4", "5", "T", "G", "B", "Space", "F5", "6", "Y", "H", "N", "", "F6", "7", "U", "J", "M", "",
    "F7", "8", "I", "K", ",", "Right Alt", "F8", "9", "O", "L", ".", "", "F9", "0", "P", ";", "/", "Right Win", "F10", "-", "[", "'", "", "", "F11",
    "=", "]", "#", "", "Menu", "F12", "Backspace", "\\", "Enter", "Right Shift", "Right Ctrl", "PrtSc", "Ins", "Del", "", "", "Left", "ScrLk", "Home",
    "End", "", "Up", "Down", "Pause", "PgUp", "PgDn", "", "", "Right", "", "Num Lock", "Num 7", "Num 4", "Num 1", "Num 0", "", "Num /", "Num 8",
    "Num 5", "Num 2", "", "", "Num *", "Num 9", "Num 6", "Num 3", "Num .", "", "Num -", "Num +", "", "", "Num Enter",
];

/// 126 lights.
pub const ELITE_2: &[&str] = &[
    "Esc", "`", "Tab", "Caps Lock", "Left Shift", "Left Ctrl", "< >", "1", "Q", "A", "Z", "Left Win", "F1", "2", "W", "S", "X", "Left Alt", "F2", "3",
    "E", "D", "C", "", "F3", "4", "R", "F", "V", "", "F4", "5", "T", "G", "B", "Space", "F5", "6", "Y", "H", "N", "", "F6", "7", "U", "J", "M", "",
    "F7", "8", "I", "K", ",", "Right Alt", "F8", "9", "O", "L", ".", "Menu", "F9", "0", "P", ";", "/", "Right Win", "F10", "-", "[", "'", "", "",
    "F11", "=", "]", "#", "", "", "F12", "Backspace", "\\", "Enter", "Right Shift", "Right Ctrl", "PrtSc", "Ins", "Del", "", "", "Left", "ScrLk",
    "Home", "End", "", "Up", "Down", "Pause", "PgUp", "PgDn", "", "", "Right", "", "Num Lock", "Num 7", "Num 4", "Num 1", "Num 0", "", "Num /",
    "Num 8", "Num 5", "Num 2", "", "Mute", "Num *", "Num 9", "Num 6", "Num 3", "Num .", "Prev", "Num -", "Num +", "Play", "Next", "Num Enter",
];

/// 71 lights.
pub const ORIGINS_60: &[&str] = &[
    "", "Esc", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "=", "", "Backspace", "Tab", "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P",
    "[", "]", "\\", "Caps Lock", "A", "S", "D", "F", "G", "H", "J", "K", "L", ";", "'", "", "Enter", "Left Shift", "", "Z", "X", "C", "V", "B", "N",
    "M", ",", ".", "/", "", "Right Shift", "Left Ctrl", "Left Win", "Left Alt", "", "Space", "", "Right Alt", "Menu", "Right Ctrl", "", "", "",
    "Right Win",
];

/// 77 lights.
pub const ORIGINS_65: &[&str] = &[
    "", "Esc", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "=", "", "Backspace", "Tab", "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P",
    "[", "]", "\\", "Caps Lock", "A", "S", "D", "F", "G", "H", "J", "K", "L", ";", "'", "", "Enter", "Left Shift", "", "Z", "X", "C", "V", "B", "N",
    "M", ",", ".", "/", "", "Right Shift", "Left Ctrl", "Left Win", "Left Alt", "", "Space", "", "Right Alt", "", "", "", "Right Win", "Home", "Del",
    "PgUp", "PgDn", "Up", "Left", "Down", "Right",
];

/// 74 lights.
pub const ORIGINS_2_65: &[&str] = &[
    "Esc", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "=", "Backspace", "Del", "Tab", "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P",
    "[", "]", "", "Home", "Caps Lock", "A", "S", "D", "F", "G", "H", "J", "K", "L", ";", "'", "#", "Enter", "PgUp", "Left Shift", "Z", "X", "C", "V",
    "B", "N", "M", ",", ".", "/", "Right Shift", "Up", "", "PgDn", "Left Ctrl", "< >", "Left Win", "Left Alt", "", "", "Space", "", "", "Right Alt",
    "Right Win", "Left", "Down", "Right",
];

/// 150 lights.
pub const FPS: &[&str] = &[
    "", "", "", "", "", "", "", "", "Esc", "`", "Tab", "Caps Lock", "Left Shift", "Left Ctrl", "F12", "=", "F9", "9", "O", "L", ",", "Menu", "Enter",
    "Left", "F1", "1", "Q", "A", "< >", "Left Win", "PrtSc", "", "F10", "0", "P", ";", ".", "", "Enter", "Down", "F2", "2", "W", "S", "Z", "Left Alt",
    "ScrLk", "Backspace", "F11", "-", "[", "'", "/", "", "", "Right", "F3", "3", "E", "D", "X", "", "Pause", "Del", "", "Num 7", "", "", "Num Lock",
    "Num 6", "", "", "F4", "4", "R", "F", "C", "Space", "Ins", "End", "", "Num 8", "", "", "Num /", "Num 1", "", "", "F5", "5", "T", "G", "V", "",
    "Home", "PgDn", "", "Num 9", "", "", "Num *", "Num 2", "", "", "F6", "6", "Y", "H", "B", "", "PgUp", "Right Shift", "", "", "", "", "Num -",
    "Num 3", "", "", "F7", "7", "U", "J", "N", "Right Alt", "]", "Right Ctrl", "", "Num 4", "", "", "Num +", "Num 0", "", "", "F8", "8", "I", "K",
    "M", "Right Win", "\\", "Up", "", "Num 5", "", "", "Num Enter", "Num .",
];

/// 93 lights.
pub const ORIGINS_CORE: &[&str] = &[
    "Esc", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "`", "1", "2", "3", "4", "5", "6", "7", "8", "Tab", "Q", "W", "E", "R", "T", "Y", "U",
    "Caps Lock", "A", "S", "D", "F", "G", "H", "J", "Left Shift", "< >", "Z", "X", "C", "V", "B", "N", "Left Ctrl", "Left Win", "Left Alt", "",
    "Space", "", "", "F8", "F9", "F10", "F11", "F12", "PrtSc", "ScrLk", "Pause", "9", "0", "-", "=", "Backspace", "Ins", "Home", "PgUp", "I", "O",
    "P", "[", "]", "\\", "Del", "End", "PgDn", "K", "L", ";", "'", "#", "Enter", "M", ",", ".", "/", "", "Right Shift", "Up", "Right Alt",
    "Right Win", "Menu", "Right Ctrl", "Left", "Down", "Right",
];

