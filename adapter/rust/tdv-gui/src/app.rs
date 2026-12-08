//! The configuration window.

use std::time::Duration;

use cpui::{App, Color, FileDialog, Style, Ui};
use tdv_core::config::{led_name, LED_COUNT};
use tdv_core::proto::{Event, Info, Request, Response};
use tdv_core::{file, key_by_code, Action, Config, LedSource, Options};

use crate::keyboard::{self, Cap, Tag};
use crate::link::{self, Found, Link, Sim, Usb};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Keys,
    Leds,
    Options,
    Monitor,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source {
    Simulated,
    Usb(usize),
}

pub struct TdvApp {
    link: Box<dyn Link>,
    pub source: Source,
    found: Vec<Found>,
    config: Config,
    info: Option<Info>,
    error: Option<String>,
    pub page: Page,
    pub layer: u8,
    pub selected: Option<u8>,
    action_text: String,
    action_error: Option<String>,
    /// The (layer, key) whose action is in the text box.
    editing: Option<(u8, u8)>,
    events: Vec<Event>,
    /// Keys held down with the pointer in the monitor (simulated adapter).
    held: Vec<u8>,
    send_text: String,
    caps: Vec<Cap>,
    notice: Option<String>,
}

impl TdvApp {
    pub fn new() -> TdvApp {
        let mut app = TdvApp {
            link: Box::new(Sim::new()),
            source: Source::Simulated,
            found: link::scan(),
            config: Config::default(),
            info: None,
            error: None,
            page: Page::Keys,
            layer: 0,
            selected: None,
            action_text: String::new(),
            action_error: None,
            editing: None,
            events: Vec::new(),
            held: Vec::new(),
            send_text: String::new(),
            caps: keyboard::caps(),
            notice: None,
        };
        app.refresh();
        app
    }

    /// Sends a request; shows an error from the link or the adapter.
    pub fn request(&mut self, req: Request) -> Option<Response> {
        match self.link.call(req) {
            Ok(Response::Error(e)) => {
                self.error = Some(e.to_string());
                None
            }
            Ok(r) => Some(r),
            Err(e) => {
                self.error = Some(e);
                None
            }
        }
    }

    pub fn refresh(&mut self) {
        if let Some(Response::Info(i)) = self.request(Request::Info) {
            self.info = Some(i);
        }
        if let Some(Response::Config(c)) = self.request(Request::GetConfig) {
            self.config = c;
        }
    }

    /// Sends a change, then reads the settings back.
    fn change(&mut self, req: Request) -> bool {
        let ok = self.request(req).is_some();
        self.refresh();
        ok
    }

    fn connect(&mut self, source: Source) {
        let link: Result<Box<dyn Link>, String> = match source {
            Source::Simulated => Ok(Box::new(Sim::new())),
            Source::Usb(i) => match self.found.get(i) {
                Some(f) => Usb::open(f).map(|u| Box::new(u) as Box<dyn Link>),
                None => Err("the adapter was unplugged".into()),
            },
        };
        match link {
            Ok(l) => {
                self.link = l;
                self.source = source;
                self.events.clear();
                self.held.clear();
                self.editing = None;
                self.error = None;
                self.refresh();
            }
            Err(e) => {
                self.error = Some(e);
            }
        }
    }

    /// Simulated key presses from the window (monitor page).
    pub fn sim_key(&mut self, code: u8, down: bool) {
        if let Some(sim) = self.link.sim() {
            sim.key(code, down);
        }
        self.poll_events();
        self.refresh();
    }

    fn poll_events(&mut self) {
        if let Some(Response::Events(ev)) = self.request(Request::PollEvents) {
            self.events.extend(ev);
            let excess = self.events.len().saturating_sub(300);
            self.events.drain(..excess);
        }
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }

    fn unsaved(&self) -> bool {
        self.info.as_ref().is_some_and(|i| i.unsaved)
    }

    /// Puts the selected key's current action in the text box when the
    /// selection or layer changes.
    fn sync_editor(&mut self) {
        let want = self.selected.map(|k| (self.layer, k));
        if want != self.editing {
            self.editing = want;
            self.action_error = None;
            self.action_text = match want {
                Some((layer, key)) => self.config.binding(layer, key).map(|a| a.to_string()).unwrap_or_default(),
                None => String::new(),
            };
        }
    }

    fn apply_action(&mut self) {
        let Some(key) = self.selected else { return };
        match Action::parse(&self.action_text) {
            Ok(action) => {
                self.action_error = None;
                self.action_text = action.to_string();
                self.change(Request::Bind { layer: self.layer, key, action });
            }
            Err(e) => self.action_error = Some(e.to_string()),
        }
    }

    // ------------------------------------------------------------------ UI

    fn header(&mut self, ui: &mut Ui<'_>) {
        let theme = ui.theme();
        let mut sources = vec![(Source::Simulated, "Simulated adapter".to_string())];
        for (i, f) in self.found.iter().enumerate() {
            if f.config_interface.is_some() {
                sources.push((Source::Usb(i), format!("{} {}", f.product, f.serial)));
            }
        }
        let unconfigurable = self.found.iter().filter(|f| f.config_interface.is_none()).count();
        let mut source = self.source;
        let unsaved = self.unsaved();
        let mut import = false;
        let mut export = false;
        let mut revert = false;
        let mut save = false;
        let mut rescan = false;
        ui.row().w_fill().px(20).py(12).gap(10).items_center().bg(theme.surface).children(|ui| {
            ui.heading("TDV 2200 adapter");
            ui.select(&mut source, &sources).w(260);
            rescan = ui.button("Rescan").ghost().small().tooltip("Look for adapters on USB").clicked();
            if unconfigurable > 0 {
                ui.text(format_args!(
                    "{unconfigurable} adapter{} on USB without a configuration interface (older firmware)",
                    if unconfigurable == 1 { "" } else { "s" }
                ))
                .muted()
                .text_sm();
            }
            if unsaved {
                ui.badge("Unsaved changes");
            }
            ui.spacer();
            import = ui.button("Import…").clicked();
            export = ui.button("Export…").clicked();
            revert = ui.button("Revert").disabled(!unsaved).tooltip("Go back to the saved settings").clicked();
            save = ui
                .button("Save")
                .primary()
                .disabled(!unsaved)
                .tooltip("Write the settings to the adapter's flash")
                .clicked();
        });
        ui.separator();
        if rescan {
            self.found = link::scan();
            self.notice = Some(match self.found.len() {
                0 => "No adapter found on USB".into(),
                1 => "Found 1 adapter".into(),
                n => format!("Found {n} adapters"),
            });
        }
        if source != self.source {
            self.connect(source);
        }
        if import {
            ui.show_file_dialog("import", FileDialog::open_file().filter("Settings", &["toml"]));
        }
        if export {
            ui.show_file_dialog("export", FileDialog::save_file().file_name("tdv2200.toml"));
        }
        if revert {
            self.change(Request::Revert);
            self.editing = None;
        }
        if save && self.change(Request::Save) {
            self.notice = Some("Saved to the adapter".into());
        }
        if let Some([path]) = ui.file_dialog_result("import") {
            let path = path.clone();
            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| file::import(&t)) {
                Ok(config) => {
                    if self.change(Request::SetConfig(config)) {
                        self.editing = None;
                        self.notice = Some("Imported; Save keeps it".into());
                    }
                }
                Err(e) => self.error = Some(format!("Couldn't import {}:\n{e}", path.display())),
            }
        }
        if let Some([path]) = ui.file_dialog_result("export") {
            let text = file::export(&self.config, "TDV 2200 adapter settings (tdv-gui)");
            match std::fs::write(path, text) {
                Ok(()) => self.notice = Some(format!("Exported to {}", path.display())),
                Err(e) => self.error = Some(format!("Couldn't write {}: {e}", path.display())),
            }
        }
    }

    fn keys_page(&mut self, ui: &mut Ui<'_>) {
        let mut layer = self.layer;
        ui.row().gap(16).items_center().children(|ui| {
            ui.segmented(&mut layer).aria_label("Layer").children(|g| {
                g.item(0u8, "Base layer");
                g.item(1u8, "Layer 1");
                g.item(2u8, "Layer 2");
                g.item(3u8, "Layer 3");
            });
            ui.text(if layer == 0 {
                "Click a key to change what it sends. Blue: changed from the default."
            } else {
                "Keys without a binding on this layer send what they send on the layer below (grey)."
            })
            .muted()
            .text_sm();
        });
        self.layer = layer;

        let config = &self.config;
        let label = |cap: &Cap| key_label(config, layer, cap.key.code);
        let drawn = keyboard::draw(ui, &self.caps, 44.0, self.selected, &[], &label);
        if let Some(code) = drawn.clicked {
            self.selected = Some(code);
        }
        self.sync_editor();
        self.key_editor(ui);
    }

    fn key_editor(&mut self, ui: &mut Ui<'_>) {
        let theme = ui.theme();
        let Some(code) = self.selected else {
            ui.text("No key selected.").muted();
            return;
        };
        let Some(key) = key_by_code(code) else { return };
        let layer = self.layer;
        let bound = self.config.binding(layer, code).cloned();
        let below = self.config.resolve(code, (1 << layer) - 1 | 1);
        let mut apply = false;
        let mut clear = false;
        let mut suggestion: Option<&'static str> = None;
        let action_error = self.action_error.clone();
        ui.card().w_fill().children(|ui| {
            ui.row().gap(10).items_center().children(|ui| {
                ui.heading(format_args!("{} · {}", key.pos, key.legend));
                if code >= 0x80 {
                    ui.badge(format_args!("modifier column, bit {}", code & 7));
                } else {
                    ui.badge(format_args!("code {code:02X}"));
                }
            });
            if layer == 0 {
                ui.text(format_args!("Default: {}", key.default_action())).muted();
            } else if bound.is_none() {
                ui.text(format_args!(
                    "No binding on layer {layer}: sends {} from layer {}.",
                    below.1, below.0
                ))
                .muted();
            }
            ui.row().w_fill().gap(8).children(|ui| {
                let input = ui
                    .text_input(&mut self.action_text)
                    .placeholder(if layer == 0 { "Default" } else { "Falls through" })
                    .response();
                if input.submitted() {
                    apply = true;
                }
                if ui.button("Set").primary().disabled(self.action_text.trim().is_empty()).clicked() {
                    apply = true;
                }
                let undo = if layer == 0 { "Use default" } else { "Fall through" };
                if ui.button(undo).disabled(bound.is_none()).clicked() {
                    clear = true;
                }
            });
            if let Some(e) = &action_error {
                ui.text(e).text_color(theme.danger).text_sm();
            }
            ui.flow().gap(6).children(|ui| {
                for s in SUGGESTIONS {
                    if ui.button(s).outline().small().clicked() {
                        suggestion = Some(s);
                    }
                }
            });
            ui.text(
                "Keys: A, 7, F13, Enter, PageDown, 0x68 … · with modifiers: Ctrl+C, Cmd+Shift+4 · a modifier: \
                 LeftAlt, AltGr · media: Mute, VolumeUp, PlayPause · Sleep · layer:1 (while held), toggle:2 · \
                 text:hello\\n · seq:Ctrl+A,Delete · none",
            )
            .muted()
            .text_sm();
        });
        if let Some(s) = suggestion {
            self.action_text = s.to_string();
            apply = true;
        }
        if apply {
            self.apply_action();
        }
        if clear {
            self.change(Request::Clear { layer, key: code });
            self.action_text.clear();
            self.action_error = None;
        }
    }

    fn leds_page(&mut self, ui: &mut Ui<'_>) {
        let lit = self.info.as_ref().map_or(0, |i| i.leds);
        let mut set: Option<(u8, LedSource)> = None;
        ui.text("What each of the keyboard's LEDs shows. The dot is the LED now.").muted();
        ui.column().gap(8).children(|ui| {
            for led in 0..LED_COUNT {
                let mut src = self.config.leds[led];
                ui.row().gap(12).items_center().children(|ui| {
                    let on = lit & (1 << led) != 0;
                    let dot = if on { Color::hex(0x35c759) } else { Color::hex(0x3d4a3f) };
                    ui.container(Style::row().size(14, 14).rounded(7).bg(dot)).children(|_| {});
                    let name = match led_name(led) {
                        "caps" => "Caps LED".to_string(),
                        "lock" => "Lock LED".to_string(),
                        n => format!("LED {n}"),
                    };
                    ui.text(name).w(90);
                    if ui.select(&mut src, &LED_CHOICES).w(180).changed() {
                        set = Some((led as u8, src));
                    }
                });
            }
        });
        if let Some((led, source)) = set {
            self.change(Request::SetLed { led, source });
        }
    }

    fn options_page(&mut self, ui: &mut Ui<'_>) {
        let theme = ui.theme();
        let mut o: Options = self.config.options;
        let rom = self.info.as_ref().is_some_and(|i| i.rom_options);
        let mut changed = false;
        let mut action: Option<Request> = None;
        ui.column().gap(14).max_w(640).children(|ui| {
            option(ui, &mut o.click, "Key click", "A click from the keyboard's beeper at each key press.", true, &mut changed);
            option(ui, &mut o.layer_beep, "Layer beep", "A beep when a layer is toggled on or off.", true, &mut changed);
            option(
                ui,
                &mut o.eager,
                "Eager key presses",
                "Report a press on the first keyboard scan, about 7 ms sooner. A noise spike can then show as a short press.",
                rom,
                &mut changed,
            );
            option(
                ui,
                &mut o.fast_serial,
                "4800 baud",
                "The keyboard sends twice as fast: each byte arrives 2 ms sooner.",
                rom,
                &mut changed,
            );
            if !rom {
                ui.text("The last two need the raw-only keyboard ROM from November 2026 or later.")
                    .text_color(theme.warning)
                    .text_sm();
            }
            ui.separator();
            ui.row().w_fill().gap(8).children(|ui| {
                if ui.button("Restart adapter").clicked() {
                    action = Some(Request::Reboot);
                }
                if ui.button("Restart into bootloader").tooltip("For new firmware: shows up as the RPI-RP2 drive").clicked() {
                    action = Some(Request::Bootloader);
                }
                ui.spacer();
                if ui.button("Restore defaults").danger().tooltip("All keys, LEDs and options; Revert undoes it until you save").clicked() {
                    action = Some(Request::Defaults);
                }
            });
        });
        if changed {
            self.change(Request::SetOptions(o));
        }
        if let Some(r) = action {
            let defaults = r == Request::Defaults;
            if self.change(r) {
                self.notice = Some(if defaults { "Defaults restored; Save keeps them".into() } else { "Sent".into() });
                self.editing = None;
            }
        }
    }

    fn monitor_page(&mut self, ui: &mut Ui<'_>) {
        let simulated = self.source == Source::Simulated;
        let info = self.info.clone();
        let layers = info.as_ref().map_or(1, |i| i.layers);
        ui.row().gap(16).items_center().children(|ui| {
            ui.text(if simulated {
                "Press keys on the drawing (hold to keep them down). The simulated computer answers Caps, Num and Scroll Lock."
            } else {
                "Key events from the keyboard, as the adapter handles them."
            })
            .muted()
            .text_sm();
        });
        ui.row().gap(8).items_center().children(|ui| {
            ui.text("Layers:").text_sm();
            for n in 0..4u8 {
                if layers & (1 << n) != 0 {
                    ui.badge(if n == 0 { "base".to_string() } else { format!("{n}") }).primary();
                }
            }
            ui.text("  LEDs:").text_sm();
            let lit = info.as_ref().map_or(0, |i| i.leds);
            for led in 0..LED_COUNT {
                let on = lit & (1 << led) != 0;
                let dot = if on { Color::hex(0x35c759) } else { Color::hex(0x3d4a3f) };
                ui.container(Style::row().size(10, 10).rounded(5).bg(dot)).children(|_| {});
            }
            if simulated {
                let host = info.as_ref().map_or(0, |i| i.host_leds);
                let names: Vec<&str> = [(1, "Num"), (2, "Caps"), (4, "Scroll")]
                    .iter()
                    .filter(|(b, _)| host & b != 0)
                    .map(|&(_, n)| n)
                    .collect();
                ui.text(format_args!(
                    "  Computer: {}",
                    if names.is_empty() { "no locks".to_string() } else { names.join(", ") + " Lock" }
                ))
                .text_sm();
            }
        });

        // Keys down: held with the pointer, or (real adapter) from the events.
        let mut down: Vec<u8> = self.held.clone();
        if !simulated {
            down.clear();
            for e in &self.events {
                if let Some(k) = e.key {
                    down.retain(|&d| d != k);
                    if e.down {
                        down.push(k);
                    }
                }
            }
        }
        let config = &self.config;
        let label = |cap: &Cap| {
            let (_, action) = config.resolve(cap.key.code, layers);
            (short_action(&action), Tag::Default)
        };
        let drawn = keyboard::draw(ui, &self.caps, 44.0, None, &down, &label);
        if simulated {
            let now = drawn.held.clone();
            let pressed: Vec<u8> = now.iter().copied().filter(|k| !self.held.contains(k)).collect();
            let released: Vec<u8> = self.held.iter().copied().filter(|k| !now.contains(k)).collect();
            self.held = now;
            for k in pressed {
                self.sim_key(k, true);
            }
            for k in released {
                self.sim_key(k, false);
            }
        } else {
            self.poll_events();
            self.refresh();
            ui.request_repaint_after(Duration::from_millis(100));
        }

        let keyboard_log: Vec<String> = match self.link.sim() {
            Some(sim) => sim.keyboard_log().iter().rev().take(14).cloned().collect(),
            None => Vec::new(),
        };
        let mut send = false;
        ui.row().w_fill().gap(16).items_start().children(|ui| {
            ui.card().w(Sizing::Grow(3.0)).children(|ui| {
                ui.text("Key events").font_medium();
                if self.events.is_empty() {
                    ui.text("None yet.").muted().text_sm();
                }
                for e in self.events.iter().rev().take(14) {
                    ui.text(format_event(e)).mono().text_sm();
                }
            });
            ui.card().w(Sizing::Grow(2.0)).children(|ui| {
                ui.text("To the keyboard").font_medium();
                ui.row().w_fill().gap(6).children(|ui| {
                    if ui.text_input(&mut self.send_text).placeholder("hex, e.g. 24 = beep").response().submitted() {
                        send = true;
                    }
                    if ui.button("Send").clicked() {
                        send = true;
                    }
                });
                if simulated {
                    for line in &keyboard_log {
                        ui.text(line).mono().text_sm();
                    }
                }
            });
        });
        if send {
            let bytes: Result<heapless::Vec<u8, 16>, ()> = self
                .send_text
                .split_whitespace()
                .map(|t| u8::from_str_radix(t, 16).map_err(|_| ()))
                .collect::<Result<Vec<u8>, ()>>()
                .and_then(|v| heapless::Vec::from_slice(&v).map_err(|_| ()));
            match bytes {
                Ok(b) if !b.is_empty() => {
                    self.change(Request::Send(b));
                    self.send_text.clear();
                }
                _ => self.error = Some("Type up to 16 bytes in hex, separated by spaces".into()),
            }
        }
    }
}

use cpui::Sizing;

fn option(ui: &mut Ui<'_>, value: &mut bool, title: &str, text: &str, enabled: bool, changed: &mut bool) {
    ui.row().w_fill().gap(16).items_center().children(|ui| {
        ui.column().w_fill().gap(2).children(|ui| {
            ui.text(title).font_medium();
            ui.text(text).muted().text_sm();
        });
        if ui.switch(value, "").disabled(!enabled).changed() {
            *changed = true;
        }
    });
}

/// The second line of a keycap on the keys page.
fn key_label(config: &Config, layer: u8, code: u8) -> (String, Tag) {
    if layer == 0 {
        let a = config.resolve(code, 1).1;
        let tag = if config.binding(0, code).is_some() { Tag::Bound } else { Tag::Default };
        (short_action(&a), tag)
    } else {
        match config.binding(layer, code) {
            Some(a) => (short_action(a), Tag::Bound),
            None => {
                let below = config.resolve(code, (1 << layer) - 1 | 1).1;
                (short_action(&below), Tag::Through)
            }
        }
    }
}

fn short_action(a: &Action) -> String {
    match a {
        Action::None => "–".into(),
        Action::Text(_) => "text".into(),
        Action::Seq(_) => "seq".into(),
        a => a.to_string(),
    }
}

fn format_event(e: &Event) -> String {
    let bytes: Vec<String> = e.bytes.iter().map(|b| format!("{b:02X}")).collect();
    let key = e.key.and_then(key_by_code).map_or(String::from("?"), |k| {
        format!("{} {}", k.pos, keyboard::short_legend(k))
    });
    let layer = if e.layer > 0 { format!(" (layer {})", e.layer) } else { String::new() };
    format!(
        "{:>8.3} s  {:<5}  {:<16} {:<4} {}{layer}",
        e.t_ms as f32 / 1000.0,
        bytes.join(" "),
        key,
        if e.down { "down" } else { "up" },
        e.action
    )
}

const SUGGESTIONS: [&str; 10] = [
    "F13", "F14", "Mute", "VolumeDown", "VolumeUp", "PlayPause", "layer:1", "toggle:1", "Sleep", "none",
];

const LED_CHOICES: [(LedSource, &str); 10] = [
    (LedSource::Off, "Off"),
    (LedSource::On, "On"),
    (LedSource::CapsLock, "Caps Lock"),
    (LedSource::NumLock, "Num Lock"),
    (LedSource::ScrollLock, "Scroll Lock"),
    (LedSource::Compose, "Compose"),
    (LedSource::Kana, "Kana"),
    (LedSource::Layer(1), "Layer 1 active"),
    (LedSource::Layer(2), "Layer 2 active"),
    (LedSource::Layer(3), "Layer 3 active"),
];

impl App for TdvApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.header(ui);
        if let Some(n) = self.notice.take() {
            ui.toast(n);
        }
        ui.scroll().w_fill().h_fill().children(|ui| {
            ui.column().w_fill().p(20).gap(14).children(|ui| {
                if let Some(e) = self.error.clone() {
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        ui.column().w_fill().children(|ui| {
                            ui.alert(e).danger();
                        });
                        if ui.button("Dismiss").ghost().small().clicked() {
                            self.error = None;
                        }
                    });
                }
                let mut page = self.page;
                ui.tabs(
                    &mut page,
                    &[(Page::Keys, "Keys"), (Page::Leds, "LEDs"), (Page::Options, "Options"), (Page::Monitor, "Monitor")],
                );
                if page != self.page && page == Page::Monitor {
                    self.poll_events();
                }
                self.page = page;
                match self.page {
                    Page::Keys => self.keys_page(ui),
                    Page::Leds => self.leds_page(ui),
                    Page::Options => self.options_page(ui),
                    Page::Monitor => self.monitor_page(ui),
                }
            });
        });
    }
}

#[allow(dead_code)]
fn _assert_sizes(_: [(); LED_COUNT]) {}
