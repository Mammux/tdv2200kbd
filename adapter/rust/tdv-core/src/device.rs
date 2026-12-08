//! The adapter's side: turning bytes from the keyboard into actions, layers
//! and LEDs, and answering configuration requests.
//!
//! The firmware wraps this with its USB and UART code; the GUI runs it as a
//! simulated adapter. Everything that reaches the outside world goes through
//! [`Output`].

use heapless::{Deque, String, Vec};

use crate::config::{LED_CAPS, LED_COUNT, LED_LOCK};
use crate::proto::{self, Error, Event, Info, Request, Response, PROTOCOL_VERSION};
use crate::{Action, Config, LAYERS, Options};

/// Keyboard commands (host -> keyboard, see docs/protocol.md).
pub mod cmd {
    pub const LED_ON: u8 = 0x01; // + LED 0-7
    pub const LED_OFF: u8 = 0x09; // + LED 0-7
    pub const RESET: u8 = 0x20;
    pub const CLICK_ON: u8 = 0x21;
    pub const CLICK_OFF: u8 = 0x22;
    pub const BEEP: u8 = 0x24;
    pub const REPORT: u8 = 0x31;
    pub const CAPS_ON: u8 = 0x32;
    pub const CAPS_OFF: u8 = 0x33;
    pub const LOCK_ON: u8 = 0x34;
    pub const LOCK_OFF: u8 = 0x35;
    pub const EAGER_ON: u8 = 0x38;
    pub const EAGER_OFF: u8 = 0x39;
    pub const BAUD_4800: u8 = 0x3A;
    pub const BAUD_2400: u8 = 0x3B;
}

/// What the adapter does in the outside world.
pub trait Output {
    /// A key's action starts (press); `Layer` and `Toggle` are handled here
    /// and never passed on.
    fn press(&mut self, action: &Action);
    /// It ends (release).
    fn release(&mut self, action: &Action);
    /// Command bytes to the keyboard.
    fn to_keyboard(&mut self, bytes: &[u8]);
    /// Writes the settings to flash; false if that failed.
    fn save(&mut self, config: &Config) -> bool;
    /// Restarts the adapter, into the UF2 bootloader if `bootloader`.
    fn reboot(&mut self, bootloader: bool);
}

const NOT_PRESSED: u8 = 0xFF;
const KEY_SLOTS: usize = 0x85;

pub struct Device {
    config: Config,
    saved: Config,
    firmware: String<16>,
    serial: String<16>,
    /// Per key: the layer whose binding its press used, so the release ends
    /// the same action even if the layers changed meanwhile.
    pressed: [u8; KEY_SLOTS],
    held: [u8; LAYERS],
    toggled: u8,
    special: u8,
    after_zero: bool,
    host_leds: u8,
    leds_sent: Option<u16>,
    events: Deque<Event, 64>,
    /// The keyboard's ROM answered 3Bh: it has the speed and debounce commands.
    pub rom_options: bool,
    baud: u16,
}

impl Device {
    /// `saved` is what was read from flash at start-up.
    pub fn new(saved: Config, firmware: &str, serial: &str) -> Device {
        let mut f = String::new();
        let _ = f.push_str(firmware);
        let mut s = String::new();
        let _ = s.push_str(serial);
        Device {
            config: saved.clone(),
            saved,
            firmware: f,
            serial: s,
            pressed: [NOT_PRESSED; KEY_SLOTS],
            held: [0; LAYERS],
            toggled: 0,
            special: 0,
            after_zero: false,
            host_leds: 0,
            leds_sent: None,
            events: Deque::new(),
            rom_options: false,
            baud: 2400,
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Active layers, bit n = layer n (layer 0 always).
    pub fn layers(&self) -> u8 {
        let mut m = 1 | self.toggled;
        for (n, &c) in self.held.iter().enumerate() {
            if c > 0 {
                m |= 1 << n;
            }
        }
        m
    }

    /// Lit LEDs, bit n = LED n.
    pub fn leds(&self) -> u16 {
        let layers = self.layers();
        let mut m = 0;
        for (i, s) in self.config.leds.iter().enumerate() {
            if s.lit(self.host_leds, layers) {
                m |= 1 << i;
            }
        }
        m
    }

    pub fn baud(&self) -> u16 {
        self.baud
    }

    /// Called once the keyboard is in raw mode: sends the options and LEDs.
    pub fn start(&mut self, out: &mut impl Output) {
        self.leds_sent = None;
        self.apply_options(None, out);
        self.sync_leds(out);
    }

    /// The computer's lock-LED report (HID output report).
    pub fn set_host_leds(&mut self, leds: u8, out: &mut impl Output) {
        self.host_leds = leds;
        self.sync_leds(out);
    }

    /// One byte from the keyboard.
    pub fn keyboard_byte(&mut self, b: u8, now_ms: u32, out: &mut impl Output) {
        if self.after_zero {
            self.after_zero = false;
            let changed = b ^ self.special;
            self.special = b;
            // Bits 1-4 are CAPS, CTRL, LOCK and SHIFT; bit 0 (ST1), 5-6 (the
            // AL1/AL2 straps) and 7 (SLUTT, also a matrix key) are not keys.
            for bit in 1..=4u8 {
                if changed & (1 << bit) != 0 {
                    let down = b & (1 << bit) != 0;
                    self.key(0x80 | bit, down, &[0x00, b], now_ms, out);
                }
            }
            return;
        }
        match b {
            0x00 => self.after_zero = true,
            0x01..=0x7F => self.key(b, true, &[b], now_ms, out),
            _ => self.key(b & 0x7F, false, &[b], now_ms, out),
        }
    }

    fn key(&mut self, key: u8, down: bool, bytes: &[u8], now_ms: u32, out: &mut impl Output) {
        let slot = key as usize;
        let (layer, action) = if down {
            if self.pressed[slot] != NOT_PRESSED {
                return; // a repeated press
            }
            let (layer, action) = self.config.resolve(key, self.layers());
            self.pressed[slot] = layer;
            (layer, action)
        } else {
            let layer = self.pressed[slot];
            if layer == NOT_PRESSED {
                return; // a release without a press (after start-up)
            }
            self.pressed[slot] = NOT_PRESSED;
            let action = self.config.action_on(layer, key).unwrap_or(Action::None);
            (layer, action)
        };
        match action {
            Action::Layer(n) => {
                let c = &mut self.held[n as usize];
                *c = if down { c.saturating_add(1) } else { c.saturating_sub(1) };
                self.sync_leds(out);
            }
            Action::Toggle(n) if down => {
                self.toggled ^= 1 << n;
                if self.config.options.layer_beep {
                    out.to_keyboard(&[cmd::BEEP]);
                }
                self.sync_leds(out);
            }
            Action::Toggle(_) => {}
            ref a if down => out.press(a),
            ref a => out.release(a),
        }
        let mut b = Vec::new();
        let _ = b.extend_from_slice(bytes);
        if self.events.is_full() {
            self.events.pop_front();
        }
        let _ = self.events.push_back(Event { t_ms: now_ms, bytes: b, key: Some(key), down, layer, action });
    }

    /// Answers one configuration request.
    pub fn handle(&mut self, req: Request, out: &mut impl Output) -> Response {
        match req {
            Request::Info => Response::Info(Info {
                protocol: PROTOCOL_VERSION,
                firmware: self.firmware.clone(),
                serial: self.serial.clone(),
                unsaved: self.config != self.saved,
                layers: self.layers(),
                leds: self.leds(),
                host_leds: self.host_leds,
                rom_options: self.rom_options,
                baud: self.baud,
            }),
            Request::GetConfig => Response::Config(self.config.clone()),
            Request::SetConfig(mut c) => {
                c.bindings.sort_unstable_by_key(|b| (b.layer, b.key));
                let old = self.config.options;
                self.config = c;
                self.after_settings_change(Some(old), out);
                Response::Ok
            }
            Request::Bind { layer, key, action } => match self.config.bind(layer, key, action) {
                Ok(()) => Response::Ok,
                Err(e) => Response::Error(Error::Config(e)),
            },
            Request::Clear { layer, key } => {
                self.config.clear(layer, key);
                Response::Ok
            }
            Request::SetLed { led, source } => {
                if led as usize >= LED_COUNT {
                    return Response::Error(Error::Config(crate::config::ConfigError::BadLed));
                }
                self.config.leds[led as usize] = source;
                self.sync_leds(out);
                Response::Ok
            }
            Request::SetOptions(o) => {
                let old = self.config.options;
                self.config.options = o;
                self.apply_options(Some(old), out);
                Response::Ok
            }
            Request::Save => {
                if out.save(&self.config) {
                    self.saved = self.config.clone();
                    Response::Ok
                } else {
                    Response::Error(Error::Storage)
                }
            }
            Request::Revert => {
                let old = self.config.options;
                self.config = self.saved.clone();
                self.after_settings_change(Some(old), out);
                Response::Ok
            }
            Request::Defaults => {
                let old = self.config.options;
                self.config = Config::default();
                self.after_settings_change(Some(old), out);
                Response::Ok
            }
            Request::Send(bytes) => {
                out.to_keyboard(&bytes);
                Response::Ok
            }
            Request::PollEvents => {
                let mut v = Vec::new();
                while !v.is_full() {
                    match self.events.pop_front() {
                        Some(e) => {
                            let _ = v.push(e);
                        }
                        None => break,
                    }
                }
                Response::Events(v)
            }
            Request::Reboot => {
                out.reboot(false);
                Response::Ok
            }
            Request::Bootloader => {
                out.reboot(true);
                Response::Ok
            }
        }
    }

    /// Decodes a framed request, answers it, and encodes the framed response
    /// into `resp`.
    pub fn handle_frame<'r>(&mut self, frame: &mut [u8], resp: &'r mut [u8], out: &mut impl Output) -> &'r [u8] {
        let response = match proto::decode::<Request>(frame) {
            Ok(req) => self.handle(req, out),
            Err(_) => Response::Error(Error::BadRequest),
        };
        match proto::encode(&response, resp) {
            Ok(b) => b,
            Err(_) => &[],
        }
    }

    fn after_settings_change(&mut self, old: Option<Options>, out: &mut impl Output) {
        // Layers and held keys refer to bindings that may be gone.
        self.toggled = 0;
        self.held = [0; LAYERS];
        self.apply_options(old, out);
        self.sync_leds(out);
    }

    fn apply_options(&mut self, old: Option<Options>, out: &mut impl Output) {
        let o = self.config.options;
        let changed = |f: fn(&Options) -> bool| old.is_none_or(|old| f(&old) != f(&o));
        if changed(|o| o.click) {
            out.to_keyboard(&[if o.click { cmd::CLICK_ON } else { cmd::CLICK_OFF }]);
        }
        if self.rom_options {
            if changed(|o| o.eager) {
                out.to_keyboard(&[if o.eager { cmd::EAGER_ON } else { cmd::EAGER_OFF }]);
            }
            if changed(|o| o.fast_serial) {
                out.to_keyboard(&[if o.fast_serial { cmd::BAUD_4800 } else { cmd::BAUD_2400 }]);
                self.baud = if o.fast_serial { 4800 } else { 2400 };
            }
        }
    }

    /// Sends LED commands for the LEDs whose state changed.
    fn sync_leds(&mut self, out: &mut impl Output) {
        let now = self.leds();
        let before = self.leds_sent.unwrap_or(!now);
        for led in 0..LED_COUNT {
            let bit = 1 << led;
            if (now ^ before) & bit == 0 {
                continue;
            }
            let on = now & bit != 0;
            let c = match led {
                LED_CAPS => if on { cmd::CAPS_ON } else { cmd::CAPS_OFF },
                LED_LOCK => if on { cmd::LOCK_ON } else { cmd::LOCK_OFF },
                n => if on { cmd::LED_ON + n as u8 } else { cmd::LED_OFF + n as u8 },
            };
            out.to_keyboard(&[c]);
        }
        self.leds_sent = Some(now);
    }
}
