//! The configuration protocol between a host tool and the adapter.
//!
//! Each message is a [`Request`] or [`Response`] encoded with postcard and
//! framed with COBS: the encoded bytes contain no zero, and a zero byte ends
//! the message. On the adapter they travel over the vendor-specific USB
//! interface (one bulk OUT and one bulk IN endpoint); the host sends one
//! request and reads one response. See docs/config-protocol.md.

use heapless::{String, Vec};
use serde::{Deserialize, Serialize};

use crate::{Action, Config, LedSource, Options};
use crate::config::ConfigError;

/// Raised when a message changes incompatibly.
pub const PROTOCOL_VERSION: u16 = 1;

/// Largest encoded message, with framing. A full configuration fits.
pub const MAX_FRAME: usize = 16 * 1024;

/// USB IDs of the adapter (pid.codes test IDs until it has its own).
pub const USB_VID: u16 = 0x1209;
pub const USB_PID: u16 = 0x0001;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Request {
    Info,
    GetConfig,
    /// Replaces all settings (import).
    SetConfig(Config),
    Bind { layer: u8, key: u8, action: Action },
    Clear { layer: u8, key: u8 },
    SetLed { led: u8, source: LedSource },
    SetOptions(Options),
    Save,
    Revert,
    Defaults,
    /// Command bytes straight to the keyboard (600 baud).
    Send(Vec<u8, 16>),
    /// Key events since the last poll, for the monitor.
    PollEvents,
    Reboot,
    Bootloader,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Response {
    Ok,
    Info(Info),
    Config(Config),
    Events(Vec<Event, 32>),
    Error(Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Error {
    Config(ConfigError),
    /// The request couldn't be decoded (a newer or older tool).
    BadRequest,
    /// The flash write failed.
    Storage,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Error::Config(e) => write!(f, "{e}"),
            Error::BadRequest => f.write_str("the adapter didn't understand the request"),
            Error::Storage => f.write_str("saving to the adapter's flash failed"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    pub protocol: u16,
    pub firmware: String<16>,
    pub serial: String<16>,
    /// Settings differ from what is saved in flash.
    pub unsaved: bool,
    /// Active layers, bit n = layer n.
    pub layers: u8,
    /// Lit LEDs, bit n = LED n (0-7 LEDs 1-8, 8 Caps, 9 Lock).
    pub leds: u16,
    /// The computer's lock LEDs (HID: bit 0 Num, 1 Caps, 2 Scroll, 3 Compose, 4 Kana).
    pub host_leds: u8,
    /// The keyboard's ROM has the speed and debounce commands.
    pub rom_options: bool,
    /// Current speed from the keyboard.
    pub baud: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// Milliseconds since the adapter started.
    pub t_ms: u32,
    /// The bytes from the keyboard (one, or two for the special column).
    pub bytes: Vec<u8, 2>,
    /// The key (as in [`crate::KeyInfo::code`]), if the bytes were a key.
    pub key: Option<u8>,
    pub down: bool,
    /// The layer whose binding was used.
    pub layer: u8,
    /// What the adapter did.
    pub action: Action,
}

/// Encodes a message into `buf` with its framing; returns the bytes to send.
pub fn encode<'b, T: Serialize>(msg: &T, buf: &'b mut [u8]) -> Result<&'b mut [u8], postcard::Error> {
    postcard::to_slice_cobs(msg, buf)
}

/// Decodes one framed message (with or without its final zero). The buffer
/// is decoded in place.
pub fn decode<'a, T: Deserialize<'a>>(frame: &'a mut [u8]) -> Result<T, postcard::Error> {
    postcard::from_bytes_cobs(frame)
}
