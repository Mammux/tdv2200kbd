extern crate std;

use std::string::ToString;
use std::vec::Vec as StdVec;

use crate::device::{cmd, Device, Output};
use crate::proto::{self, Request, Response};
use crate::*;

fn act(s: &str) -> Action {
    Action::parse(s).unwrap_or_else(|e| panic!("{s}: {e}"))
}

#[test]
fn actions_round_trip() {
    for s in [
        "F13", "A", "7", "0", "Enter", "PageDown", "Ctrl+C", "Cmd+Shift+4", "LeftAlt", "AltGr",
        "RightCmd", "Ctrl+Shift", "Mute", "VolumeUp", "Sleep", "layer:1", "toggle:3", "none",
        "text:make\\n", "text:hello world", "seq:Ctrl+A,Delete", "0x87", "International1",
    ] {
        let a = act(s);
        let shown = a.to_string();
        assert_eq!(act(&shown), a, "{s} -> {shown}");
    }
    assert_eq!(act("ctrl+c").to_string(), "Ctrl+C");
    assert_eq!(act("Option+Return").to_string(), "Alt+Enter");
    assert_eq!(act("0x68").to_string(), "F13");
    assert_eq!(act("leftalt"), Action::Key(Chord { mods: usage::LEFT_ALT, usage: 0 }));
}

#[test]
fn bad_actions() {
    for s in ["", "Ctrl+", "Hyper+C", "layer:0", "layer:4", "toggle:x", "NoSuchKey", "text:Æ"] {
        assert!(Action::parse(s).is_err(), "{s} should fail");
    }
    assert!(Action::parse(&("text:".to_string() + &"x".repeat(33))).is_err());
}

#[test]
fn text_keeps_spaces() {
    assert_eq!(act("text: a b "), Action::Text(heapless::String::try_from(" a b ").unwrap()));
}

#[test]
fn keys_by_name() {
    assert_eq!(find_key("G51").unwrap().legend, "FUNK [STOP PRINT]");
    assert_eq!(find_key("funk").unwrap().pos, "G51");
    assert_eq!(find_key("EKSP").unwrap().pos, "D99");
    assert_eq!(find_key("EKSP INNS").unwrap().pos, "D99");
    assert_eq!(find_key("7np").unwrap().pos, "D51");
    assert_eq!(find_key("LOCK").unwrap().code, 0x83);
    assert_eq!(find_key("B11").unwrap().code, 0x84);
    assert!(find_key("---").is_none());
    assert_eq!(keys::MATRIX.len(), 123);
}

#[test]
fn layers_fall_through() {
    let mut c = Config::default();
    let k = find_key("K").unwrap().code;
    c.bind(1, k, act("Up")).unwrap();
    assert_eq!(c.resolve(k, 0b01).1, act("K"));
    assert_eq!(c.resolve(k, 0b11), (1, act("Up")));
    let j = find_key("J").unwrap().code;
    assert_eq!(c.resolve(j, 0b11), (0, act("J")));
    // Binding a layer-0 key to its default removes the binding.
    c.bind(0, k, act("F13")).unwrap();
    c.bind(0, k, act("K")).unwrap();
    assert!(c.binding(0, k).is_none());
}

#[derive(Default)]
struct Rec {
    pressed: StdVec<String>,
    released: StdVec<String>,
    keyboard: StdVec<u8>,
    saved: Option<Config>,
}

impl Output for Rec {
    fn press(&mut self, a: &Action) {
        self.pressed.push(a.to_string());
    }
    fn release(&mut self, a: &Action) {
        self.released.push(a.to_string());
    }
    fn to_keyboard(&mut self, b: &[u8]) {
        self.keyboard.extend_from_slice(b);
    }
    fn save(&mut self, c: &Config) -> bool {
        self.saved = Some(c.clone());
        true
    }
    fn reboot(&mut self, _: bool) {}
}

#[test]
fn device_keys_modifiers_and_layers() {
    let mut cfg = Config::default();
    let lock = find_key("LOCK").unwrap().code;
    let k = find_key("K").unwrap().code;
    cfg.bind(0, lock, act("toggle:1")).unwrap();
    cfg.bind(1, k, act("Up")).unwrap();
    cfg.leds[0] = LedSource::Layer(1);
    let mut d = Device::new(cfg, "test", "1");
    let mut o = Rec::default();
    d.start(&mut o);
    o.keyboard.clear();

    // Special column: SHIFT down then up (with the AL1/AL2 straps set).
    for b in [0x00, 0x70, 0x00, 0x60] {
        d.keyboard_byte(b, 0, &mut o);
    }
    assert_eq!(o.pressed, ["LeftShift"]);
    assert_eq!(o.released, ["LeftShift"]);

    // K types k; LOCK toggles layer 1, which lights LED 1; then K is Up.
    d.keyboard_byte(k, 0, &mut o);
    d.keyboard_byte(k | 0x80, 0, &mut o);
    for b in [0x00, 0x68, 0x00, 0x60] {
        d.keyboard_byte(b, 0, &mut o);
    }
    assert_eq!(d.layers(), 0b11);
    assert_eq!(o.keyboard, [cmd::LED_ON]);
    d.keyboard_byte(k, 0, &mut o);
    // Toggling layer 1 off while K is held: the release still ends "Up".
    for b in [0x00, 0x68, 0x00, 0x60] {
        d.keyboard_byte(b, 0, &mut o);
    }
    d.keyboard_byte(k | 0x80, 0, &mut o);
    assert_eq!(o.pressed, ["LeftShift", "K", "Up"]);
    assert_eq!(o.released, ["LeftShift", "K", "Up"]);
    assert_eq!(d.layers(), 0b01);

    // The monitor sees every key event.
    let Response::Events(ev) = d.handle(Request::PollEvents, &mut o) else { panic!() };
    assert_eq!(ev.len(), 10);
    assert_eq!(ev[0].bytes.as_slice(), [0x00, 0x70]);
    assert_eq!(ev[0].key, Some(0x84));
}

#[test]
fn caps_led_follows_host() {
    let mut d = Device::new(Config::default(), "t", "1");
    let mut o = Rec::default();
    d.start(&mut o);
    assert!(o.keyboard.contains(&cmd::CAPS_OFF));
    o.keyboard.clear();
    d.set_host_leds(0x02, &mut o);
    assert_eq!(o.keyboard, [cmd::CAPS_ON]);
    d.set_host_leds(0x03, &mut o); // Num Lock: no LED shows it by default
    assert_eq!(o.keyboard, [cmd::CAPS_ON]);
}

#[test]
fn save_revert_defaults() {
    let mut d = Device::new(Config::default(), "t", "1");
    let mut o = Rec::default();
    let k = find_key("FUNK").unwrap().code;
    let info = |d: &mut Device, o: &mut Rec| match d.handle(Request::Info, o) {
        Response::Info(i) => i,
        r => panic!("{r:?}"),
    };
    assert!(!info(&mut d, &mut o).unsaved);
    d.handle(Request::Bind { layer: 0, key: k, action: act("F13") }, &mut o);
    assert!(info(&mut d, &mut o).unsaved);
    d.handle(Request::Save, &mut o);
    assert!(!info(&mut d, &mut o).unsaved);
    assert!(o.saved.is_some());
    d.handle(Request::Defaults, &mut o);
    assert!(info(&mut d, &mut o).unsaved);
    d.handle(Request::Revert, &mut o);
    assert_eq!(d.config().binding(0, k), Some(&act("F13")));
}

#[test]
fn options_need_the_rom() {
    let mut d = Device::new(Config::default(), "t", "1");
    let mut o = Rec::default();
    d.start(&mut o);
    assert!(!o.keyboard.contains(&cmd::BAUD_4800), "old ROM: no speed command");
    d.rom_options = true;
    o.keyboard.clear();
    d.start(&mut o);
    assert!(o.keyboard.contains(&cmd::BAUD_4800) && o.keyboard.contains(&cmd::EAGER_ON));
    assert_eq!(d.baud(), 4800);
}

#[test]
fn frames_round_trip() {
    let mut cfg = Config::default();
    // A full configuration still fits a frame.
    for (i, k) in keys::MATRIX.iter().enumerate().take(120) {
        cfg.bind((i % 4) as u8, k.code, act("text:abcdefghijklmnopqrstuvwxyz012345")).unwrap();
    }
    let mut d = Device::new(cfg.clone(), "t", "1");
    let mut o = Rec::default();
    let mut req = [0u8; 64];
    let frame = proto::encode(&Request::GetConfig, &mut req).unwrap();
    assert_eq!(*frame.last().unwrap(), 0);
    assert!(!frame[..frame.len() - 1].contains(&0));
    let mut resp = std::vec![0u8; proto::MAX_FRAME];
    let out = d.handle_frame(frame, &mut resp, &mut o).to_vec();
    let mut out = out;
    let Response::Config(back) = proto::decode::<Response>(&mut out).unwrap() else { panic!() };
    assert_eq!(back, cfg);
    // Garbage is answered, not fatal.
    let mut junk = [0x02, 0x7F, 0]; // request number 127
    let out = d.handle_frame(&mut junk, &mut resp, &mut o).to_vec();
    let mut out = out;
    assert_eq!(proto::decode::<Response>(&mut out).unwrap(), Response::Error(proto::Error::BadRequest));
}

#[cfg(feature = "std")]
#[test]
fn settings_file_round_trip() {
    let text = r#"
version = 1
[layer.0]
FUNK = "F13"
C99 = "LeftAlt"
G1 = "text:make\\n"
[layer.1]
K = "Up"
V = "Mute"
LOCK = "Ctrl+Shift+4"
[modifiers]
LOCK = "toggle:1"
[leds]
caps = "caps"
1 = "layer:1"
[options]
click = true
baud = 2400
"#;
    let c = file::import(text).unwrap();
    assert_eq!(c.binding(0, find_key("G51").unwrap().code), Some(&act("F13")));
    assert_eq!(c.binding(0, 0x83), Some(&act("toggle:1")));
    assert_eq!(c.binding(1, 0x83), Some(&act("Ctrl+Shift+4")));
    assert_eq!(c.leds[0], LedSource::Layer(1));
    assert!(c.options.click && !c.options.fast_serial && c.options.eager);
    let out = file::export(&c, "test");
    assert!(out.contains("G51 = \"F13\""), "{out}");
    assert!(out.contains("[modifiers]\nLOCK = \"toggle:1\""), "{out}");
    assert_eq!(file::import(&out).unwrap(), c);

    let err = file::import("[layer.0]\nNOPE = \"F1\"\nG1 = \"Hyper+X\"\n[leds]\n9 = \"on\"").unwrap_err();
    assert_eq!(err.lines().count(), 3, "{err}");
}
