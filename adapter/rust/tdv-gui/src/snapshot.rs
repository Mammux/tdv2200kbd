//! Draws the pages without a window, for checking the layout and for the
//! documentation's screenshots.

use std::path::Path;

use cpui::{Context, Offscreen, Theme};
use tdv_core::proto::Request;
use tdv_core::{find_key, Action};

use crate::app::{Page, TdvApp};

pub fn run(dir: &Path) {
    std::fs::create_dir_all(dir).expect("can't create the snapshot folder");
    let mut app = TdvApp::new();
    // Example settings, as in the man page.
    let bind = |app: &mut TdvApp, layer, key: &str, action: &str| {
        let key = find_key(key).unwrap().code;
        app.request(Request::Bind { layer, key, action: Action::parse(action).unwrap() });
    };
    bind(&mut app, 0, "FUNK", "F13");
    bind(&mut app, 0, "LOCK", "toggle:1");
    for (k, a) in [("H", "Left"), ("J", "Down"), ("K", "Up"), ("L", "Right"), ("V", "Mute")] {
        bind(&mut app, 1, k, a);
    }
    app.request(Request::SetLed { led: 0, source: tdv_core::LedSource::Layer(1) });
    app.refresh();

    check_clicks();

    shoot(&mut app, dir, "keys", Theme::light(), |a| {
        a.page = Page::Keys;
        a.selected = Some(find_key("FUNK").unwrap().code);
    });
    shoot(&mut app, dir, "keys-layer1", Theme::dark(), |a| {
        a.layer = 1;
        a.selected = Some(find_key("K").unwrap().code);
    });
    shoot(&mut app, dir, "leds", Theme::light(), |a| a.page = Page::Leds);
    shoot(&mut app, dir, "options", Theme::light(), |a| a.page = Page::Options);
    shoot(&mut app, dir, "monitor", Theme::light(), |a| {
        a.page = Page::Monitor;
        // Shift+K, then LOCK (layer 1 on), then K again (now Up), then Caps.
        let shift = find_key("SHIFT").unwrap().code;
        let k = find_key("K").unwrap().code;
        let lock = find_key("LOCK").unwrap().code;
        let caps = find_key("CAPS").unwrap().code;
        for (key, down) in [(shift, true), (k, true), (k, false), (shift, false), (lock, true), (lock, false), (k, true), (k, false), (caps, true), (caps, false)] {
            a.sim_key(key, down);
        }
        a.request(Request::Send(heapless::Vec::from_slice(&[0x24]).unwrap()));
    });
}

fn shoot(app: &mut TdvApp, dir: &Path, name: &str, theme: Theme, setup: impl FnOnce(&mut TdvApp)) {
    setup(app);
    let mut target = Offscreen::new(1180.0, 820.0, 1.0).expect("no fonts for drawing");
    let mut ctx = Context::new(Theme { motion: 0.0, ..theme });
    for _ in 0..3 {
        ctx.frame(&mut target, app);
    }
    let image = target.snapshot();
    let mut rgba = Vec::with_capacity(image.pixels.len() * 4);
    for &p in &image.pixels {
        rgba.extend([(p >> 16) as u8, (p >> 8) as u8, p as u8, 0xff]);
    }
    let path = dir.join(format!("{name}.png"));
    std::fs::write(&path, cpui_render::png::encode(image.width, image.height, &rgba)).unwrap();
    println!("{}", path.display());
}

/// Clicks and holds keys through simulated pointer input, as a person would.
fn check_clicks() {
    let mut app = TdvApp::new();
    let mut target = Offscreen::new(1180.0, 820.0, 1.0).expect("no fonts for drawing");
    let mut ctx = Context::new(Theme { motion: 0.0, ..Theme::light() });
    let mut frame = |ctx: &mut Context, app: &mut TdvApp| {
        ctx.frame(&mut target, app);
        ctx.input.pressed = false;
        ctx.input.released = false;
    };
    frame(&mut ctx, &mut app);
    frame(&mut ctx, &mut app);
    // The J key on the keys page (see keys.png).
    ctx.input.pointer = Some((436.0, 365.0));
    frame(&mut ctx, &mut app);
    ctx.input.pressed = true;
    frame(&mut ctx, &mut app);
    ctx.input.released = true;
    frame(&mut ctx, &mut app);
    let j = find_key("J").unwrap().code;
    assert_eq!(app.selected, Some(j), "clicking J selects it");

    // Monitor: holding K sends a press, letting go a release.
    app.page = Page::Monitor;
    frame(&mut ctx, &mut app);
    frame(&mut ctx, &mut app);
    ctx.input.pointer = Some((480.0, 381.0));
    frame(&mut ctx, &mut app);
    ctx.input.pressed = true;
    frame(&mut ctx, &mut app);
    let k = find_key("K").unwrap().code;
    assert!(app.events().iter().any(|e| e.key == Some(k) && e.down), "holding K presses it");
    ctx.input.released = true;
    frame(&mut ctx, &mut app);
    frame(&mut ctx, &mut app);
    assert!(app.events().iter().any(|e| e.key == Some(k) && !e.down), "letting go releases it");
    println!("pointer checks passed");
}
