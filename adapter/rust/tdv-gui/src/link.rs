//! Talking to an adapter: a simulated one in this process, or a real one over
//! USB. Both speak the protocol in `tdv_core::proto`.

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use nusb::MaybeFuture;
use nusb::descriptors::TransferType;
use nusb::transfer::{Bulk, Direction, In, Out};
use tdv_core::device::{cmd, Device, Output};
use tdv_core::proto::{self, Request, Response, MAX_FRAME, USB_PID, USB_VID};
use tdv_core::{Action, Config};

pub trait Link {
    /// Sends one request and waits for the answer.
    fn call(&mut self, req: Request) -> Result<Response, String>;
    /// The simulated adapter, which also takes key presses from the window.
    fn sim(&mut self) -> Option<&mut Sim> {
        None
    }
}

// ---------------------------------------------------------------------------
// Simulated adapter

/// The adapter's own logic ([`Device`]) with a pretend keyboard and computer
/// around it. Requests go through the real encoding, so the simulator also
/// checks the protocol.
pub struct Sim {
    dev: Device,
    out: SimWorld,
    start: Instant,
    /// The keyboard's modifier-column bitmap (AL1 and AL2 straps set, as on
    /// your keyboard).
    special: u8,
}

/// What the simulated adapter's outputs reach.
#[derive(Default)]
struct SimWorld {
    /// The computer's lock LEDs: bit 0 Num, 1 Caps, 2 Scroll.
    host_leds: u8,
    host_leds_changed: bool,
    /// Commands the keyboard received, newest last.
    keyboard_log: Vec<String>,
}

impl Output for SimWorld {
    fn press(&mut self, action: &Action) {
        // The pretend computer toggles its lock states as a real one does.
        if let Action::Key(c) = action {
            let bit = match c.usage {
                0x53 => 0x01,
                0x39 => 0x02,
                0x47 => 0x04,
                _ => 0,
            };
            if bit != 0 {
                self.host_leds ^= bit;
                self.host_leds_changed = true;
            }
        }
    }

    fn release(&mut self, _action: &Action) {}

    fn to_keyboard(&mut self, bytes: &[u8]) {
        for &b in bytes {
            push(&mut self.keyboard_log, format!("{b:02X}  {}", describe_command(b)));
        }
    }

    fn save(&mut self, _config: &Config) -> bool {
        push(&mut self.keyboard_log, "(settings saved to flash)".into());
        true
    }

    fn reboot(&mut self, bootloader: bool) {
        let what = if bootloader { "(restart into the UF2 bootloader)" } else { "(restart)" };
        push(&mut self.keyboard_log, what.into());
    }
}

fn push(log: &mut Vec<String>, line: String) {
    if log.len() >= 200 {
        log.remove(0);
    }
    log.push(line);
}

pub fn describe_command(b: u8) -> String {
    match b {
        0x01..=0x08 => format!("LED {} on", b),
        0x09..=0x10 => format!("LED {} off", b - 8),
        cmd::RESET => "reset".into(),
        cmd::CLICK_ON => "key click on".into(),
        cmd::CLICK_OFF => "key click off".into(),
        cmd::BEEP => "beep".into(),
        0x25 => "LEDs 1-8 off".into(),
        cmd::REPORT => "report modifier column".into(),
        cmd::CAPS_ON => "Caps LED on".into(),
        cmd::CAPS_OFF => "Caps LED off".into(),
        cmd::LOCK_ON => "Lock LED on".into(),
        cmd::LOCK_OFF => "Lock LED off".into(),
        cmd::EAGER_ON => "eager presses on".into(),
        cmd::EAGER_OFF => "eager presses off".into(),
        cmd::BAUD_4800 => "send at 4800 baud".into(),
        cmd::BAUD_2400 => "send at 2400 baud".into(),
        _ => "(ignored)".into(),
    }
}

impl Sim {
    pub fn new() -> Sim {
        let mut dev = Device::new(Config::default(), "simulated", "SIM-0001");
        dev.rom_options = true;
        let mut out = SimWorld::default();
        dev.start(&mut out);
        Sim { dev, out, start: Instant::now(), special: 0x60 }
    }

    fn now_ms(&self) -> u32 {
        self.start.elapsed().as_millis() as u32
    }

    /// The pretend keyboard sends a key press or release: matrix keys as
    /// their code, the modifier column (81h-84h) as a new bitmap.
    pub fn key(&mut self, code: u8, down: bool) {
        let now = self.now_ms();
        let bytes: Vec<u8> = if code >= 0x80 {
            let bit = 1 << (code & 7);
            self.special = if down { self.special | bit } else { self.special & !bit };
            vec![0x00, self.special]
        } else {
            vec![if down { code } else { code | 0x80 }]
        };
        for b in bytes {
            self.dev.keyboard_byte(b, now, &mut self.out);
        }
        if std::mem::take(&mut self.out.host_leds_changed) {
            self.dev.set_host_leds(self.out.host_leds, &mut self.out);
        }
    }

    pub fn keyboard_log(&self) -> &[String] {
        &self.out.keyboard_log
    }
}

impl Link for Sim {
    fn call(&mut self, req: Request) -> Result<Response, String> {
        let mut frame = vec![0u8; MAX_FRAME];
        let frame = proto::encode(&req, &mut frame).map_err(|e| e.to_string())?;
        let mut resp = vec![0u8; MAX_FRAME];
        let mut answer = self.dev.handle_frame(frame, &mut resp, &mut self.out).to_vec();
        proto::decode(&mut answer).map_err(|e| e.to_string())
    }

    fn sim(&mut self) -> Option<&mut Sim> {
        Some(self)
    }
}

// ---------------------------------------------------------------------------
// Real adapters over USB

/// An adapter found on USB.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub serial: String,
    pub product: String,
    /// Its configuration interface, if the firmware has one.
    pub config_interface: Option<u8>,
    id: nusb::DeviceId,
}

/// Lists adapters plugged in.
pub fn scan() -> Vec<Found> {
    let Ok(devices) = nusb::list_devices().wait() else { return Vec::new() };
    devices
        .filter(|d| d.vendor_id() == USB_VID && d.product_id() == USB_PID)
        .map(|d| Found {
            serial: d.serial_number().unwrap_or("?").to_string(),
            product: d.product_string().unwrap_or("TDV 2200 adapter").to_string(),
            config_interface: d.interfaces().find(|i| i.class() == 0xFF).map(|i| i.interface_number()),
            id: d.id(),
        })
        .collect()
}

/// A connection to a real adapter's configuration interface: one bulk OUT and
/// one bulk IN endpoint, one framed request then one framed response.
pub struct Usb {
    out: nusb::io::EndpointWrite<Bulk>,
    inp: nusb::io::EndpointRead<Bulk>,
}

impl Usb {
    pub fn open(found: &Found) -> Result<Usb, String> {
        let number = found
            .config_interface
            .ok_or("this adapter's firmware has no configuration interface yet")?;
        let info = nusb::list_devices()
            .wait()
            .map_err(|e| e.to_string())?
            .find(|d| d.id() == found.id)
            .ok_or("the adapter was unplugged")?;
        let device = info.open().wait().map_err(|e| format!("can't open the adapter: {e}"))?;
        let interface = device
            .claim_interface(number)
            .wait()
            .map_err(|e| format!("can't claim the configuration interface: {e}"))?;
        let desc = interface.descriptor().ok_or("no interface descriptor")?;
        let bulk = |dir: Direction| {
            desc.endpoints()
                .find(|e| e.transfer_type() == TransferType::Bulk && e.direction() == dir)
                .map(|e| e.address())
        };
        let ep_out = bulk(Direction::Out).ok_or("no bulk OUT endpoint")?;
        let ep_in = bulk(Direction::In).ok_or("no bulk IN endpoint")?;
        let mut out = interface.endpoint::<Bulk, Out>(ep_out).map_err(|e| e.to_string())?.writer(4096);
        let mut inp = interface.endpoint::<Bulk, In>(ep_in).map_err(|e| e.to_string())?.reader(4096);
        out.set_write_timeout(Duration::from_secs(2));
        inp.set_read_timeout(Duration::from_secs(2));
        Ok(Usb { out, inp })
    }
}

impl Link for Usb {
    fn call(&mut self, req: Request) -> Result<Response, String> {
        let mut buf = vec![0u8; MAX_FRAME];
        let frame = proto::encode(&req, &mut buf).map_err(|e| e.to_string())?;
        self.out.write_all(frame).map_err(|e| e.to_string())?;
        self.out.flush_end().map_err(|e| e.to_string())?;
        let mut answer = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            self.inp.read_exact(&mut byte).map_err(|e| format!("no answer from the adapter: {e}"))?;
            answer.push(byte[0]);
            if byte[0] == 0 {
                break;
            }
            if answer.len() > MAX_FRAME {
                return Err("the adapter's answer is too long".into());
            }
        }
        proto::decode(&mut answer).map_err(|e| format!("can't read the adapter's answer: {e}"))
    }
}
