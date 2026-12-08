//! The adapter's settings: key bindings per layer, what the LEDs show, and
//! options.

use heapless::Vec;
use serde::{Deserialize, Serialize};

use crate::{Action, LAYERS, key_by_code};

/// Most bindings the adapter keeps (all layers together).
pub const BINDINGS_MAX: usize = 256;

/// LEDs: 0-7 are LEDs 1-8, then the Caps and Lock LEDs.
pub const LED_COUNT: usize = 10;
pub const LED_CAPS: usize = 8;
pub const LED_LOCK: usize = 9;

/// A key's action on one layer. On layer 0 it replaces the key's default; on
/// a higher layer, keys without a binding send what they send on the layer
/// below.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub layer: u8,
    pub key: u8,
    pub action: Action,
}

/// What an LED shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LedSource {
    Off,
    On,
    CapsLock,
    NumLock,
    ScrollLock,
    Compose,
    Kana,
    /// Lit while this layer is active.
    Layer(u8),
}

impl LedSource {
    pub const CHOICES: [LedSource; 10] = [
        LedSource::Off,
        LedSource::On,
        LedSource::CapsLock,
        LedSource::NumLock,
        LedSource::ScrollLock,
        LedSource::Compose,
        LedSource::Kana,
        LedSource::Layer(1),
        LedSource::Layer(2),
        LedSource::Layer(3),
    ];

    /// As written in the settings file and on the command line.
    pub fn name(&self) -> &'static str {
        match self {
            LedSource::Off => "off",
            LedSource::On => "on",
            LedSource::CapsLock => "caps",
            LedSource::NumLock => "num",
            LedSource::ScrollLock => "scroll",
            LedSource::Compose => "compose",
            LedSource::Kana => "kana",
            LedSource::Layer(1) => "layer:1",
            LedSource::Layer(2) => "layer:2",
            LedSource::Layer(3) => "layer:3",
            LedSource::Layer(_) => "layer:?",
        }
    }

    pub fn parse(s: &str) -> Option<LedSource> {
        Self::CHOICES.iter().copied().find(|c| c.name().eq_ignore_ascii_case(s.trim()))
    }

    /// Whether the LED is lit, given the computer's lock-LED report and the
    /// active layers (bit n = layer n).
    pub fn lit(&self, host_leds: u8, layers: u8) -> bool {
        match self {
            LedSource::Off => false,
            LedSource::On => true,
            LedSource::NumLock => host_leds & 0x01 != 0,
            LedSource::CapsLock => host_leds & 0x02 != 0,
            LedSource::ScrollLock => host_leds & 0x04 != 0,
            LedSource::Compose => host_leds & 0x08 != 0,
            LedSource::Kana => host_leds & 0x10 != 0,
            LedSource::Layer(n) => layers & (1 << n) != 0,
        }
    }
}

/// Names of the LEDs in the settings file: "1"-"8", "caps", "lock".
pub fn led_name(led: usize) -> &'static str {
    ["1", "2", "3", "4", "5", "6", "7", "8", "caps", "lock"][led]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Options {
    /// Key click from the keyboard's beeper.
    pub click: bool,
    /// A beep when a layer is toggled on or off.
    pub layer_beep: bool,
    /// Key presses reported on the first scan (raw-only ROM, Nov 2026 or later).
    pub eager: bool,
    /// Keyboard sends at 4800 baud (same ROM).
    pub fast_serial: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { click: false, layer_beep: false, eager: true, fast_serial: true }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub bindings: Vec<Binding, BINDINGS_MAX>,
    pub leds: [LedSource; LED_COUNT],
    pub options: Options,
}

impl Default for Config {
    fn default() -> Self {
        let mut leds = [LedSource::Off; LED_COUNT];
        leds[LED_CAPS] = LedSource::CapsLock;
        Config { bindings: Vec::new(), leds, options: Options::default() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConfigError {
    UnknownKey,
    BadLayer,
    Full,
    BadLed,
}

impl core::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            ConfigError::UnknownKey => "no such key",
            ConfigError::BadLayer => "layers are 0 to 3",
            ConfigError::Full => "too many bindings",
            ConfigError::BadLed => "no such LED",
        })
    }
}

impl Config {
    /// The binding of `key` on exactly this layer.
    pub fn binding(&self, layer: u8, key: u8) -> Option<&Action> {
        self.bindings.iter().find(|b| b.layer == layer && b.key == key).map(|b| &b.action)
    }

    pub fn bind(&mut self, layer: u8, key: u8, action: Action) -> Result<(), ConfigError> {
        if layer as usize >= LAYERS {
            return Err(ConfigError::BadLayer);
        }
        let info = key_by_code(key).ok_or(ConfigError::UnknownKey)?;
        // Binding a layer-0 key to its default is the same as no binding.
        if layer == 0 && action == info.default_action() {
            self.clear(layer, key);
            return Ok(());
        }
        // Kept sorted by layer and key, so equal settings compare equal.
        match self.bindings.binary_search_by_key(&(layer, key), |b| (b.layer, b.key)) {
            Ok(i) => {
                self.bindings[i].action = action;
                Ok(())
            }
            Err(i) => self
                .bindings
                .insert(i, Binding { layer, key, action })
                .map_err(|_| ConfigError::Full),
        }
    }

    pub fn clear(&mut self, layer: u8, key: u8) {
        self.bindings.retain(|b| !(b.layer == layer && b.key == key));
    }

    /// What `key` sends when the layers in `layers` are active (bit n = layer
    /// n; layer 0 is always active): the binding on the highest active layer
    /// that has one, else the key's default. Also returns that layer.
    pub fn resolve(&self, key: u8, layers: u8) -> (u8, Action) {
        for layer in (1..LAYERS as u8).rev() {
            if layers & (1 << layer) != 0 {
                if let Some(a) = self.binding(layer, key) {
                    return (layer, a.clone());
                }
            }
        }
        let action = match self.binding(0, key) {
            Some(a) => a.clone(),
            None => key_by_code(key).map(|k| k.default_action()).unwrap_or(Action::None),
        };
        (0, action)
    }

    /// The action of `key` on exactly `layer`, or None where it falls through
    /// to the layer below.
    pub fn action_on(&self, layer: u8, key: u8) -> Option<Action> {
        if layer == 0 {
            Some(self.resolve(key, 1).1)
        } else {
            self.binding(layer, key).cloned()
        }
    }
}
