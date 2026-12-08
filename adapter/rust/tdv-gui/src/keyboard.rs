//! The TDV 2200 drawn as keycaps, placed by their position names (ISO 9995
//! grid: row letter A-G from the bottom, column number; 99 is left of 0, and
//! 47-54 are the right-hand block).

use cpui::{Color, Style, Ui};
use tdv_core::{all_keys, key_by_code, KeyInfo};

/// One keycap on screen, in key units.
#[derive(Clone, Copy, Debug)]
pub struct Cap {
    pub key: &'static KeyInfo,
    /// Position drawn (B11 is the second Shift, the same key as B99).
    pub pos: &'static str,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Width and height of the whole keyboard, in key units.
pub const SIZE: (f32, f32) = (25.0, 7.0);

const MAIN: f32 = 1.25; // where column 0 starts
const RIGHT: f32 = 17.0; // where column 47 starts

pub fn caps() -> Vec<Cap> {
    let mut v: Vec<Cap> = all_keys().filter_map(|k| place(k, k.pos)).collect();
    if let Some(shift) = key_by_code(0x84).and_then(|k| place(k, "B11")) {
        v.push(shift);
    }
    v
}

fn place(key: &'static KeyInfo, pos: &'static str) -> Option<Cap> {
    let row = pos.as_bytes()[0];
    let col: u32 = pos[1..].parse().ok()?;
    let y = match row {
        b'G' => 0.0,
        b'F' => 1.0,
        b'E' => 2.0,
        b'D' => 3.0,
        b'C' => 4.0,
        b'B' => 5.0,
        b'A' => 6.0,
        _ => return None,
    };
    let (mut w, mut h) = (1.0, 1.0);
    let x = if (47..=54).contains(&col) {
        match pos {
            "A51" => w = 2.0, // keypad 0
            "B54" => h = 2.0, // keypad ENTER
            _ => {}
        }
        RIGHT + (col - 47) as f32
    } else {
        let c = col as f32;
        match (row, col) {
            (_, 99) if row == b'B' => {
                w = MAIN + 1.25; // left Shift
                0.0
            }
            (_, 99) => 0.0, // EKSP INNS, Squiggle: the far-left column
            (b'G' | b'E', _) => MAIN + c,
            (b'D', 0) => {
                w = 1.5;
                MAIN
            }
            (b'D', 13) => {
                w = 1.5;
                MAIN + 1.5 + 12.0
            }
            (b'D', _) => MAIN + 1.5 + c - 1.0,
            (b'C', 0) => {
                w = 1.75;
                MAIN
            }
            (b'C', 13) => {
                w = 1.25;
                MAIN + 1.75 + 12.0
            }
            (b'C', _) => MAIN + 1.75 + c - 1.0,
            (b'B', 11) => {
                w = 2.75; // right Shift
                MAIN + 1.25 + 11.0
            }
            (b'B', _) => MAIN + 1.25 + c,
            (b'A', 5) => {
                w = 7.0; // space bar
                MAIN + 3.25
            }
            _ => return None,
        }
    };
    Some(Cap { key, pos, x, y, w, h })
}

/// Keycap colours, after the photos of your keyboard.
pub fn cap_color(cap: &Cap) -> Color {
    let pos = cap.pos;
    let col: u32 = pos[1..].parse().unwrap_or(0);
    let row = pos.as_bytes()[0];
    if cap.key.is_blank() {
        return Color::hex(0x8f8a80); // blank keys
    }
    match (row, col) {
        (b'G', 0..=8) => Color::hex(0xb08a6c),           // ESC, P1-P8: brown
        (b'G', 9..=14) | (b'G', 47..=54) => Color::hex(0xdc8f54), // NOTIS keys: orange
        (b'F', 47..=49) => Color::hex(0xdc8f54),
        _ if cap.key.code >= 0x80 || col == 99 || matches!(pos, "C13" | "D13" | "E13" | "E14") => {
            Color::hex(0xc6bba6) // modifiers and the big keys: darker beige
        }
        _ => Color::hex(0xe6dcc8), // beige
    }
}

/// The keycap text without the second-level labels in brackets and the
/// keypad marker.
pub fn short_legend(key: &KeyInfo) -> String {
    // Long names from the layout document, shortened to fit a keycap.
    const SHORT: &[(&str, &str)] = &[
        ("NewParagraph", "New ¶"),
        ("CartridgeReturn", "Return"),
        ("LineFeed", "Line feed"),
        ("RollUp RollLeft", "Roll ↑"),
        ("RollDown RollRight", "Roll ↓"),
        ("FieldLeft", "Field ←"),
        ("FieldRight", "Field →"),
        ("TABLeft", "Tab ←"),
        ("TABRight", "Tab →"),
        ("TAB+ TAB-", "Tab ±"),
        ("Squiggle", "∿"),
        ("EKSP INNS", "EKSP"),
        ("(... ...)", "( … )"),
        ("/aaa aaa", "/aaa"),
        ("Left", "←"),
        ("Right", "→"),
        ("Up", "↑"),
        ("Down", "↓"),
    ];
    if let Some((_, short)) = SHORT.iter().find(|(long, _)| *long == key.legend) {
        return short.to_string();
    }
    let mut s = key.legend.to_string();
    if let Some(i) = s.find(" [") {
        s.truncate(i);
    }
    s.replace(" (np)", "")
}

/// How the second line of a keycap is shown.
#[derive(Clone, Copy, PartialEq)]
pub enum Tag {
    /// The key's default.
    Default,
    /// Changed on this layer.
    Bound,
    /// Nothing on this layer: falls through to the layer below.
    Through,
}

pub struct Drawn {
    /// A key clicked this frame.
    pub clicked: Option<u8>,
    /// Keys the pointer is holding down this frame.
    pub held: Vec<u8>,
}

/// Draws the keyboard `unit` pixels per key. `label` gives each key's second
/// line; `lit` keys show as pressed.
pub fn draw(
    ui: &mut Ui<'_>,
    caps: &[Cap],
    unit: f32,
    selected: Option<u8>,
    lit: &[u8],
    label: &dyn Fn(&Cap) -> (String, Tag),
) -> Drawn {
    let theme = ui.theme();
    let gap = 3.0;
    let (w, h) = (SIZE.0 * unit, SIZE.1 * unit);
    let mut drawn = Drawn { clicked: None, held: Vec::new() };
    ui.container(Style::stack().size(w, h)).children(|ui| {
        for cap in caps {
            let (text, tag) = label(cap);
            let is_selected = selected == Some(cap.key.code);
            let down = lit.contains(&cap.key.code);
            let face = cap_color(cap);
            let face = if down { face.mix(Color::hex(0x000000), 0.25) } else { face };
            let border = if is_selected { theme.accent } else { face.mix(Color::hex(0x000000), 0.3) };
            let style = Style::column()
                .size(cap.w * unit - gap, cap.h * unit - gap)
                .offset(cap.x * unit, cap.y * unit)
                .bg(face)
                .rounded(5.0)
                .border(if is_selected { 2.5 } else { 1.0 }, border)
                .p(3.0)
                .gap(1.0);
            let ink = Color::hex(0x2a2520);
            let tag_color = match tag {
                Tag::Bound => Color::hex(0x1d5fc4),
                Tag::Default => Color::hex(0x5e564b),
                Tag::Through => Color::hex(0x7a7063),
            };
            let legend = short_legend(cap.key);
            let (_, response) = ui
                .container(style)
                .hover(|s| s.border(if is_selected { 2.5 } else { 1.5 }, theme.accent))
                .children_with_response(|ui| {
                    ui.text(if cap.key.is_blank() { String::new() } else { legend })
                        .text_size(10.0)
                        .text_color(ink)
                        .font_medium()
                        .line_clamp(2);
                    ui.spacer();
                    ui.text(text).text_size(9.0).text_color(tag_color).truncate();
                });
            if response.clicked() {
                drawn.clicked = Some(cap.key.code);
            }
            if response.pressed() {
                drawn.held.push(cap.key.code);
            }
        }
    });
    drawn
}

#[cfg(test)]
mod tests {
    #[test]
    fn far_left_keys_are_placed() {
        let caps = super::caps();
        for p in ["D99", "C99", "B99", "B11", "E0", "D0", "C0", "A5", "B54", "A51"] {
            let c = caps.iter().find(|c| c.pos == p).unwrap_or_else(|| panic!("{p} missing"));
            println!("{p}: x {} y {} w {} h {} code {:02X}", c.x, c.y, c.w, c.h, c.key.code);
        }
        // No two keycaps overlap.
        for (i, a) in caps.iter().enumerate() {
            for b in &caps[i + 1..] {
                let overlap = a.x < b.x + b.w - 0.01 && b.x < a.x + a.w - 0.01 && a.y < b.y + b.h - 0.01 && b.y < a.y + a.h - 0.01;
                assert!(!overlap, "{} overlaps {}", a.pos, b.pos);
            }
        }
        assert_eq!(caps.len(), 123 + 4 + 1);
        assert!(caps.iter().all(|c| c.x >= 0.0 && c.x + c.w <= super::SIZE.0 && c.y + c.h <= super::SIZE.1));
    }
}
