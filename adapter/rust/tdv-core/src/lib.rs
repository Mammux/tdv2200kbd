//! The TDV 2200 adapter's keys, actions and settings, and the protocol the
//! `tdv` tools use to change them.
//!
//! The same code runs in three places: the adapter firmware (no_std), the
//! `tdv` command-line tool and the GUI, which also uses [`device::Device`] as
//! a simulated adapter.

#![cfg_attr(not(feature = "std"), no_std)]

pub mod action;
pub mod config;
pub mod device;
#[cfg(feature = "std")]
pub mod file;
pub mod keys;
pub mod proto;
pub mod usage;

pub use action::{Action, Chord};
pub use config::{Config, LedSource, Options};

/// Layers 0 (the normal key map) to 3.
pub const LAYERS: usize = 4;

/// One key of the TDV 2200.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyInfo {
    /// 00h-7Fh: the raw press code (row * 16 + column). 81h-84h: a key of the
    /// modifier column (80h + its bit in the special-column report).
    pub code: u8,
    /// Position name from the layout document (ISO 9995 grid), such as `G51`.
    pub pos: &'static str,
    /// What the keycap says.
    pub legend: &'static str,
    /// USB keyboard usage it sends by default, 0 for none.
    pub default_usage: u8,
}

impl KeyInfo {
    pub fn default_action(&self) -> Action {
        Action::from_usage(self.default_usage)
    }

    /// A blank key (the column-50 keys marked `---`).
    pub fn is_blank(&self) -> bool {
        self.legend == "---"
    }
}

/// Every key: the matrix keys, then the modifier column.
pub fn all_keys() -> impl Iterator<Item = &'static KeyInfo> {
    keys::MATRIX.iter().chain(keys::SPECIAL.iter())
}

pub fn key_by_code(code: u8) -> Option<&'static KeyInfo> {
    all_keys().find(|k| k.code == code)
}

/// A key by position (`G51`, `B11`) or keycap legend (`FUNK`, `"EKSP INNS"`,
/// `EKSP`, `7np`), ignoring case. A legend that matches several keys is not
/// found: use the position.
pub fn find_key(name: &str) -> Option<&'static KeyInfo> {
    let name = name.trim();
    if name.eq_ignore_ascii_case("B11") {
        return key_by_code(0x84); // the right Shift is the same key as B99
    }
    if let Some(k) = all_keys().find(|k| k.pos.eq_ignore_ascii_case(name)) {
        return Some(k);
    }
    // "7np" -> "7 (np)"
    let mut np: heapless::String<16> = heapless::String::new();
    let wanted = match name.strip_suffix("np").or_else(|| name.strip_suffix("NP")) {
        Some(stem) if !stem.is_empty() => {
            let _ = np.push_str(stem.trim());
            let _ = np.push_str(" (np)");
            np.as_str()
        }
        _ => name,
    };
    let mut found = None;
    for k in all_keys().filter(|k| !k.is_blank()) {
        let full = k.legend.eq_ignore_ascii_case(wanted);
        let first = k.legend.split(' ').next().is_some_and(|w| w.eq_ignore_ascii_case(wanted));
        if full || first {
            if found.is_some() {
                return None; // ambiguous
            }
            found = Some(k);
        }
    }
    found
}

#[cfg(test)]
mod tests;
