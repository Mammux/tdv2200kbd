//! What a key sends, written as in the `tdv` man page: `F13`, `Ctrl+C`,
//! `LeftAlt`, `Mute`, `layer:1`, `toggle:2`, `text:hello`, `seq:Ctrl+A,Delete`,
//! `none`.

use core::fmt;

use heapless::{String, Vec};
use serde::{Deserialize, Serialize};

use crate::usage::{self, MODIFIERS, MODIFIER_KEYS};
use crate::LAYERS;

/// Longest `text:` action, in characters.
pub const TEXT_MAX: usize = 32;
/// Most keys in a `seq:` action.
pub const SEQ_MAX: usize = 8;

/// A key with modifiers: `usage` 0 is a modifier on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chord {
    /// HID modifier bits (bit 0 left Ctrl ... bit 7 right GUI).
    pub mods: u8,
    /// HID keyboard usage, 0 for none.
    pub usage: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// Sends nothing.
    None,
    /// A keyboard key, with or without modifiers, or a modifier on its own.
    Key(Chord),
    /// A consumer-page usage (media keys).
    Media(u16),
    /// A system control: power off, sleep, wake.
    System(u8),
    /// Layer N while the key is held.
    Layer(u8),
    /// Layer N on or off at each press.
    Toggle(u8),
    /// Types the text (US layout).
    Text(String<TEXT_MAX>),
    /// Sends the keys one after the other.
    Seq(Vec<Chord, SEQ_MAX>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    UnknownKey,
    UnknownModifier,
    BadLayer,
    TextTooLong,
    TextCharacter,
    SeqTooLong,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ParseError::Empty => "nothing given",
            ParseError::UnknownKey => "unknown key name",
            ParseError::UnknownModifier => "unknown modifier (Ctrl, Shift, Alt, Cmd, AltGr …)",
            ParseError::BadLayer => "layers are 0 to 3",
            ParseError::TextTooLong => "text is limited to 32 characters",
            ParseError::TextCharacter => "text can only use characters on a US keyboard",
            ParseError::SeqTooLong => "a sequence has at most 8 keys",
        })
    }
}

impl Action {
    /// Parses an action as written in the man page.
    pub fn parse(s: &str) -> Result<Action, ParseError> {
        let t = s.trim();
        if t.is_empty() {
            return Err(ParseError::Empty);
        }
        if t.eq_ignore_ascii_case("none") {
            return Ok(Action::None);
        }
        if strip_prefix_ci(t, "text:").is_some() {
            // The text is taken as written, trailing spaces too; \n and \t are escapes.
            return parse_text(text_after_colon(s));
        }
        if let Some(rest) = strip_prefix_ci(t, "layer:") {
            return layer_number(rest).map(Action::Layer);
        }
        if let Some(rest) = strip_prefix_ci(t, "toggle:") {
            return layer_number(rest).map(Action::Toggle);
        }
        if let Some(rest) = strip_prefix_ci(t, "seq:") {
            let mut v = Vec::new();
            for part in rest.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                v.push(parse_chord(part)?).map_err(|_| ParseError::SeqTooLong)?;
            }
            if v.is_empty() {
                return Err(ParseError::Empty);
            }
            return Ok(Action::Seq(v));
        }
        if !t.contains('+') {
            if let Some(u) = usage::media_by_name(t) {
                return Ok(Action::Media(u));
            }
            if let Some(u) = usage::system_by_name(t) {
                return Ok(Action::System(u));
            }
        }
        parse_chord(t).map(Action::Key)
    }

    /// The action of a key that has no binding: its default USB key.
    pub fn from_usage(usage: u8) -> Action {
        match usage {
            0 => Action::None,
            u => match usage::modifier_bit(u) {
                Some(bit) => Action::Key(Chord { mods: bit, usage: 0 }),
                None => Action::Key(Chord { mods: 0, usage: u }),
            },
        }
    }

    /// The layer this action switches, if any.
    pub fn layer(&self) -> Option<u8> {
        match self {
            Action::Layer(n) | Action::Toggle(n) => Some(*n),
            _ => None,
        }
    }
}

fn strip_prefix_ci<'s>(s: &'s str, prefix: &str) -> Option<&'s str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &s[prefix.len()..])
}

fn text_after_colon(s: &str) -> &str {
    let s = s.trim_start();
    &s[5..]
}

fn layer_number(s: &str) -> Result<u8, ParseError> {
    match s.trim().parse::<u8>() {
        Ok(n) if (n as usize) < LAYERS && n > 0 => Ok(n),
        _ => Err(ParseError::BadLayer),
    }
}

fn parse_text(s: &str) -> Result<Action, ParseError> {
    let mut out: String<TEXT_MAX> = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        let c = if c == '\\' {
            match chars.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('\\') => '\\',
                _ => return Err(ParseError::TextCharacter),
            }
        } else {
            c
        };
        if usage::char_chord(c).is_none() {
            return Err(ParseError::TextCharacter);
        }
        out.push(c).map_err(|_| ParseError::TextTooLong)?;
    }
    if out.is_empty() {
        return Err(ParseError::Empty);
    }
    Ok(Action::Text(out))
}

/// `F13`, `Ctrl+C`, `Cmd+Shift+4`, `LeftAlt`.
pub fn parse_chord(s: &str) -> Result<Chord, ParseError> {
    let parts: Vec<&str, 8> = {
        let mut v = Vec::new();
        for p in s.split('+') {
            v.push(p.trim()).map_err(|_| ParseError::UnknownKey)?;
        }
        v
    };
    let (last, mods_part) = parts.split_last().ok_or(ParseError::Empty)?;
    let mut mods = 0;
    for m in mods_part {
        mods |= usage::modifier_by_name(m).ok_or(ParseError::UnknownModifier)?;
    }
    if last.is_empty() {
        // "Ctrl+" or a lone "+"
        return Err(ParseError::UnknownKey);
    }
    if let Some(u) = usage::key_by_name(last) {
        return Ok(Chord { mods, usage: u });
    }
    if let Some(m) = usage::modifier_by_name(last) {
        return Ok(Chord { mods: mods | m, usage: 0 });
    }
    Err(ParseError::UnknownKey)
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.usage == 0 {
            // A modifier key on its own: "LeftAlt"; several: "Ctrl+Shift".
            if let Some((_, name)) = MODIFIER_KEYS.iter().find(|&&(m, _)| m == self.mods) {
                return f.write_str(name);
            }
        }
        let mut first = true;
        for bit in 0..8 {
            let m = 1u8 << bit;
            if self.mods & m != 0 {
                let name = MODIFIERS.iter().find(|&&(b, _)| b == m).map(|&(_, n)| n).unwrap_or("?");
                if !first {
                    f.write_str("+")?;
                }
                f.write_str(name)?;
                first = false;
            }
        }
        if self.usage != 0 {
            if !first {
                f.write_str("+")?;
            }
            match usage::key_name(self.usage) {
                Some(n) => write!(f, "{n}")?,
                None => write!(f, "0x{:02X}", self.usage)?,
            }
        }
        Ok(())
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Action::None => f.write_str("none"),
            Action::Key(c) => write!(f, "{c}"),
            Action::Media(u) => match usage::MEDIA.iter().find(|&&(m, _)| m == *u) {
                Some((_, n)) => f.write_str(n),
                None => write!(f, "media:0x{u:03X}"),
            },
            Action::System(u) => match usage::SYSTEM.iter().find(|&&(m, _)| m == *u) {
                Some((_, n)) => f.write_str(n),
                None => write!(f, "system:0x{u:02X}"),
            },
            Action::Layer(n) => write!(f, "layer:{n}"),
            Action::Toggle(n) => write!(f, "toggle:{n}"),
            Action::Text(t) => {
                f.write_str("text:")?;
                for c in t.chars() {
                    match c {
                        '\n' => f.write_str("\\n")?,
                        '\t' => f.write_str("\\t")?,
                        '\\' => f.write_str("\\\\")?,
                        c => write!(f, "{c}")?,
                    }
                }
                Ok(())
            }
            Action::Seq(v) => {
                f.write_str("seq:")?;
                for (i, c) in v.iter().enumerate() {
                    if i > 0 {
                        f.write_str(",")?;
                    }
                    write!(f, "{c}")?;
                }
                Ok(())
            }
        }
    }
}
