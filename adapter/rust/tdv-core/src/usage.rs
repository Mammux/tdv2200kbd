//! Names of USB HID usages, as written in actions (`F13`, `PageDown`, `Mute`).

/// Keyboard page (07h) usages by name. The first name of a usage is the one
/// shown; the others are accepted when parsing.
pub const KEYS: &[(u8, &str)] = &[
    (0x28, "Enter"), (0x28, "Return"),
    (0x29, "Escape"), (0x29, "Esc"),
    (0x2A, "Backspace"),
    (0x2B, "Tab"),
    (0x2C, "Space"),
    (0x2D, "Minus"),
    (0x2E, "Equal"),
    (0x2F, "LeftBracket"),
    (0x30, "RightBracket"),
    (0x31, "Backslash"),
    (0x32, "NonUSHash"),
    (0x33, "Semicolon"),
    (0x34, "Quote"), (0x34, "Apostrophe"),
    (0x35, "Grave"),
    (0x36, "Comma"),
    (0x37, "Period"), (0x37, "Dot"),
    (0x38, "Slash"),
    (0x39, "CapsLock"),
    (0x46, "PrintScreen"),
    (0x47, "ScrollLock"),
    (0x48, "Pause"),
    (0x49, "Insert"),
    (0x4A, "Home"),
    (0x4B, "PageUp"),
    (0x4C, "Delete"),
    (0x4D, "End"),
    (0x4E, "PageDown"),
    (0x4F, "Right"),
    (0x50, "Left"),
    (0x51, "Down"),
    (0x52, "Up"),
    (0x53, "NumLock"),
    (0x54, "KpSlash"),
    (0x55, "KpAsterisk"),
    (0x56, "KpMinus"),
    (0x57, "KpPlus"),
    (0x58, "KpEnter"),
    (0x59, "Kp1"), (0x5A, "Kp2"), (0x5B, "Kp3"), (0x5C, "Kp4"), (0x5D, "Kp5"),
    (0x5E, "Kp6"), (0x5F, "Kp7"), (0x60, "Kp8"), (0x61, "Kp9"), (0x62, "Kp0"),
    (0x63, "KpDot"),
    (0x64, "NonUSBackslash"),
    (0x65, "Application"),
    (0x67, "KpEqual"),
    (0x74, "Execute"),
    (0x75, "Help"),
    (0x76, "Menu"),
    (0x77, "Select"),
    (0x78, "Stop"),
    (0x79, "Again"),
    (0x7A, "Undo"),
    (0x7B, "Cut"),
    (0x7C, "Copy"),
    (0x7D, "Paste"),
    (0x7E, "Find"),
    (0x85, "KpComma"),
    (0x87, "International1"), (0x88, "International2"), (0x89, "International3"),
    (0x8A, "International4"), (0x8B, "International5"),
    (0x90, "Lang1"), (0x91, "Lang2"),
];

/// Consumer page (0Ch) usages: media keys.
pub const MEDIA: &[(u16, &str)] = &[
    (0x00E2, "Mute"),
    (0x00E9, "VolumeUp"),
    (0x00EA, "VolumeDown"),
    (0x00CD, "PlayPause"),
    (0x00B5, "NextTrack"),
    (0x00B6, "PreviousTrack"),
    (0x00B7, "StopMedia"),
    (0x00B8, "Eject"),
    (0x006F, "BrightnessUp"),
    (0x0070, "BrightnessDown"),
];

/// Generic desktop page (01h) system controls.
pub const SYSTEM: &[(u8, &str)] = &[(0x81, "PowerOff"), (0x82, "Sleep"), (0x83, "Wake")];

/// Modifier bits as in the HID keyboard report.
pub const LEFT_CTRL: u8 = 0x01;
pub const LEFT_SHIFT: u8 = 0x02;
pub const LEFT_ALT: u8 = 0x04;
pub const LEFT_GUI: u8 = 0x08;
pub const RIGHT_CTRL: u8 = 0x10;
pub const RIGHT_SHIFT: u8 = 0x20;
pub const RIGHT_ALT: u8 = 0x40;
pub const RIGHT_GUI: u8 = 0x80;

/// Modifier names, for `Ctrl+C` and for a modifier on its own (`LeftAlt`).
/// The first name of a bit is the one shown.
pub const MODIFIERS: &[(u8, &str)] = &[
    (LEFT_CTRL, "Ctrl"), (LEFT_CTRL, "Control"), (LEFT_CTRL, "LeftCtrl"), (LEFT_CTRL, "LeftControl"),
    (LEFT_SHIFT, "Shift"), (LEFT_SHIFT, "LeftShift"),
    (LEFT_ALT, "Alt"), (LEFT_ALT, "Option"), (LEFT_ALT, "Opt"), (LEFT_ALT, "LeftAlt"),
    (LEFT_ALT, "LeftOption"),
    (LEFT_GUI, "Cmd"), (LEFT_GUI, "Gui"), (LEFT_GUI, "Command"), (LEFT_GUI, "Win"),
    (LEFT_GUI, "Super"), (LEFT_GUI, "Meta"), (LEFT_GUI, "LeftGui"), (LEFT_GUI, "LeftCmd"),
    (LEFT_GUI, "LeftWin"),
    (RIGHT_CTRL, "RightCtrl"), (RIGHT_CTRL, "RightControl"),
    (RIGHT_SHIFT, "RightShift"),
    (RIGHT_ALT, "AltGr"), (RIGHT_ALT, "RightAlt"), (RIGHT_ALT, "RightOption"),
    (RIGHT_GUI, "RightCmd"), (RIGHT_GUI, "RightGui"), (RIGHT_GUI, "RightWin"),
];

/// The names used when showing a modifier on its own (a key that works like
/// that modifier).
pub const MODIFIER_KEYS: &[(u8, &str)] = &[
    (LEFT_CTRL, "LeftCtrl"), (LEFT_SHIFT, "LeftShift"), (LEFT_ALT, "LeftAlt"),
    (LEFT_GUI, "LeftCmd"), (RIGHT_CTRL, "RightCtrl"), (RIGHT_SHIFT, "RightShift"),
    (RIGHT_ALT, "AltGr"), (RIGHT_GUI, "RightCmd"),
];

/// Keyboard usage for a name such as `A`, `7`, `F13`, `PageDown` or `0x68`.
pub fn key_by_name(name: &str) -> Option<u8> {
    let b = name.as_bytes();
    if b.len() == 1 {
        let c = b[0].to_ascii_uppercase();
        if c.is_ascii_uppercase() {
            return Some(0x04 + (c - b'A'));
        }
        if c.is_ascii_digit() {
            return Some(if c == b'0' { 0x27 } else { 0x1E + (c - b'1') });
        }
    }
    if let Some(hex) = name.strip_prefix("0x").or_else(|| name.strip_prefix("0X")) {
        return u8::from_str_radix(hex, 16).ok().filter(|&u| u >= 0x04 && u < 0xE0);
    }
    if let Some(n) = name.strip_prefix('F').or_else(|| name.strip_prefix('f')) {
        if let Ok(n) = n.parse::<u8>() {
            return match n {
                1..=12 => Some(0x3A + n - 1),
                13..=24 => Some(0x68 + n - 13),
                _ => None,
            };
        }
    }
    KEYS.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)).map(|&(u, _)| u)
}

/// The name of a keyboard usage, if it has one other than a number.
pub fn key_name(usage: u8) -> Option<KeyName> {
    match usage {
        0x04..=0x1D => Some(KeyName::Char(b'A' + usage - 0x04)),
        0x1E..=0x26 => Some(KeyName::Char(b'1' + usage - 0x1E)),
        0x27 => Some(KeyName::Char(b'0')),
        0x3A..=0x45 => Some(KeyName::F(usage - 0x3A + 1)),
        0x68..=0x73 => Some(KeyName::F(usage - 0x68 + 13)),
        _ => KEYS.iter().find(|&&(u, _)| u == usage).map(|&(_, n)| KeyName::Name(n)),
    }
}

/// How a keyboard usage is written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyName {
    Char(u8),
    F(u8),
    Name(&'static str),
}

impl core::fmt::Display for KeyName {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            KeyName::Char(c) => write!(f, "{}", *c as char),
            KeyName::F(n) => write!(f, "F{n}"),
            KeyName::Name(n) => f.write_str(n),
        }
    }
}

pub fn modifier_by_name(name: &str) -> Option<u8> {
    MODIFIERS.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)).map(|&(m, _)| m)
}

pub fn media_by_name(name: &str) -> Option<u16> {
    MEDIA.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)).map(|&(u, _)| u)
}

pub fn system_by_name(name: &str) -> Option<u8> {
    SYSTEM.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)).map(|&(u, _)| u)
}

/// HID modifier bit for a modifier usage (E0h-E7h).
pub fn modifier_bit(usage: u8) -> Option<u8> {
    (0xE0..=0xE7).contains(&usage).then(|| 1 << (usage - 0xE0))
}

/// The key and modifiers that type `c` with a US layout, as `text:` uses.
pub fn char_chord(c: char) -> Option<(u8, u8)> {
    const SHIFTED_DIGITS: &[u8; 10] = b")!@#$%^&*(";
    let c = u8::try_from(c as u32).ok()?;
    let plain = |u| Some((0, u));
    let shift = |u| Some((LEFT_SHIFT, u));
    match c {
        b'a'..=b'z' => plain(0x04 + c - b'a'),
        b'A'..=b'Z' => shift(0x04 + c - b'A'),
        b'1'..=b'9' => plain(0x1E + c - b'1'),
        b'0' => plain(0x27),
        b'\n' => plain(0x28),
        b'\t' => plain(0x2B),
        b' ' => plain(0x2C),
        _ => {
            if let Some(i) = SHIFTED_DIGITS.iter().position(|&s| s == c) {
                return shift(if i == 0 { 0x27 } else { 0x1E + i as u8 - 1 });
            }
            const PAIRS: &[(u8, u8, u8)] = &[
                (b'-', b'_', 0x2D), (b'=', b'+', 0x2E), (b'[', b'{', 0x2F), (b']', b'}', 0x30),
                (b'\\', b'|', 0x31), (b';', b':', 0x33), (b'\'', b'"', 0x34), (b'`', b'~', 0x35),
                (b',', b'<', 0x36), (b'.', b'>', 0x37), (b'/', b'?', 0x38),
            ];
            PAIRS.iter().find_map(|&(p, s, u)| {
                if c == p {
                    plain(u)
                } else if c == s {
                    shift(u)
                } else {
                    None
                }
            })
        }
    }
}
