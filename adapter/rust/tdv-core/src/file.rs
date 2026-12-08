//! The settings file (`tdv export` / `tdv import`), in TOML:
//!
//! ```toml
//! version = 1
//!
//! [layer.0]
//! G51 = "F13"            # FUNK
//!
//! [layer.1]
//! C8 = "Up"              # K
//!
//! [modifiers]
//! LOCK = "toggle:1"
//!
//! [leds]
//! caps = "caps"
//! 1 = "layer:1"
//!
//! [options]
//! click = false
//! ```

use std::fmt::Write as _;

use crate::config::{led_name, LED_COUNT};
use crate::{find_key, key_by_code, Action, Config, LedSource, LAYERS};

/// Writes all settings. Keys appear by position, with their legend as a
/// comment.
pub fn export(config: &Config, comment: &str) -> String {
    let mut s = String::new();
    if !comment.is_empty() {
        let _ = writeln!(s, "# {comment}");
    }
    let _ = writeln!(s, "version = 1");
    let mut modifiers = String::new();
    for layer in 0..LAYERS as u8 {
        let mut table = String::new();
        let mut bindings: Vec<_> = config.bindings.iter().filter(|b| b.layer == layer).collect();
        bindings.sort_by_key(|b| b.key);
        for b in bindings {
            let Some(k) = key_by_code(b.key) else { continue };
            let value = toml_string(&b.action.to_string());
            if b.key >= 0x80 {
                let line = format!("{} = {value}\n", k.legend);
                if layer == 0 {
                    modifiers.push_str(&line);
                } else {
                    table.push_str(&line);
                }
            } else {
                let lhs = format!("{} = {value}", k.pos);
                let _ = writeln!(table, "{lhs:<24} # {}", k.legend);
            }
        }
        if !table.is_empty() {
            let _ = write!(s, "\n[layer.{layer}]\n{table}");
        }
    }
    if !modifiers.is_empty() {
        let _ = write!(s, "\n[modifiers]\n{modifiers}");
    }
    let _ = write!(s, "\n[leds]\n");
    for led in 0..LED_COUNT {
        let _ = writeln!(s, "{} = \"{}\"", led_name(led), config.leds[led].name());
    }
    let o = &config.options;
    let _ = write!(
        s,
        "\n[options]\nclick = {}\nlayer-beep = {}\neager = {}\nbaud = {}\n",
        o.click,
        o.layer_beep,
        o.eager,
        if o.fast_serial { 4800 } else { 2400 }
    );
    s
}

fn toml_string(v: &str) -> String {
    let mut s = String::from("\"");
    for c in v.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

/// Reads a settings file. Settings it leaves out keep their defaults; any
/// error rejects the whole file.
pub fn import(text: &str) -> Result<Config, String> {
    let table: toml::Table = text.parse().map_err(|e: toml::de::Error| e.message().to_string())?;
    let mut config = Config::default();
    let mut errors = Vec::new();
    for (name, value) in &table {
        match (name.as_str(), value) {
            ("version", toml::Value::Integer(1)) => {}
            ("version", v) => errors.push(format!("version {v} is not supported")),
            ("layer", toml::Value::Table(layers)) => {
                for (n, keys) in layers {
                    let layer = match n.parse::<u8>() {
                        Ok(l) if (l as usize) < LAYERS => l,
                        _ => {
                            errors.push(format!("[layer.{n}]: layers are 0 to 3"));
                            continue;
                        }
                    };
                    let Some(keys) = keys.as_table() else {
                        errors.push(format!("layer.{n} must be a table"));
                        continue;
                    };
                    bind_all(&mut config, layer, keys, &format!("layer.{n}"), &mut errors);
                }
            }
            ("modifiers", toml::Value::Table(keys)) => {
                bind_all(&mut config, 0, keys, "modifiers", &mut errors);
            }
            ("leds", toml::Value::Table(leds)) => {
                for (led, v) in leds {
                    let i = (0..LED_COUNT).find(|&i| led_name(i).eq_ignore_ascii_case(led));
                    let src = v.as_str().and_then(LedSource::parse);
                    match (i, src) {
                        (Some(i), Some(src)) => config.leds[i] = src,
                        (None, _) => errors.push(format!("[leds] {led}: LEDs are 1-8, caps and lock")),
                        (_, None) => errors.push(format!(
                            "[leds] {led}: use off, on, caps, num, scroll, compose, kana or layer:1-3"
                        )),
                    }
                }
            }
            ("options", toml::Value::Table(opts)) => {
                for (k, v) in opts {
                    let o = &mut config.options;
                    match (k.as_str(), v) {
                        ("click", toml::Value::Boolean(b)) => o.click = *b,
                        ("layer-beep", toml::Value::Boolean(b)) => o.layer_beep = *b,
                        ("eager", toml::Value::Boolean(b)) => o.eager = *b,
                        ("baud", toml::Value::Integer(4800)) => o.fast_serial = true,
                        ("baud", toml::Value::Integer(2400)) => o.fast_serial = false,
                        ("baud", _) => errors.push("[options] baud is 2400 or 4800".into()),
                        (k, _) => errors.push(format!("[options] {k}: unknown option or wrong type")),
                    }
                }
            }
            (other, _) => errors.push(format!("unknown section {other}")),
        }
    }
    if errors.is_empty() { Ok(config) } else { Err(errors.join("\n")) }
}

fn bind_all(config: &mut Config, layer: u8, keys: &toml::Table, section: &str, errors: &mut Vec<String>) {
    for (name, v) in keys {
        let Some(key) = find_key(name) else {
            errors.push(format!("[{section}] {name}: no such key (or the legend is not unique)"));
            continue;
        };
        if section == "modifiers" && key.code < 0x80 {
            errors.push(format!("[modifiers] {name}: not a modifier key; put it under [layer.0]"));
            continue;
        }
        let action = match v.as_str().map(Action::parse) {
            Some(Ok(a)) => a,
            Some(Err(e)) => {
                errors.push(format!("[{section}] {name}: {e}"));
                continue;
            }
            None => {
                errors.push(format!("[{section}] {name}: the action must be a string"));
                continue;
            }
        };
        if let Err(e) = config.bind(layer, key.code, action) {
            errors.push(format!("[{section}] {name}: {e}"));
        }
    }
}
