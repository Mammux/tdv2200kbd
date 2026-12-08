# Rust adapter firmware

Work in progress; see [the plan](../../docs/rust-plan.md). The CircuitPython
firmware in [`../usb`](../usb) is still the one to use as a keyboard.

The command-line tool `tdv` isn't written yet (the window below does the same things); its man page
[`tdv-cli/tdv.1`](tdv-cli/tdv.1) describes how it will work
(`man ./tdv-cli/tdv.1` to read it, or open [`tdv-cli/tdv.1.html`](tdv-cli/tdv.1.html);
`tdv-cli/make-html.sh` regenerates the HTML).

## Configuration window (`tdv-gui`)

![The keys page](tdv-gui/screenshots/keys.png)

A desktop app for the adapter's settings, made with
[cpui](https://github.com/DEEIX-AI/cpui) (rendered on the CPU, no GPU or
web view):

* **Keys:** the TDV 2200 drawn as it is, coloured like the real keycaps.
  Click a key, type what it should send (`F13`, `Ctrl+C`, `Mute`, `layer:1`
  …, as in the man page) or pick a suggestion. Four layers; blue marks
  changes, grey what falls through from the layer below.
* **LEDs:** what each of the ten LEDs shows (a lock state, a layer, on, off).
* **Options:** key click, layer beep, eager presses, 4800 baud; restart,
  bootloader, defaults.
* **Monitor:** every key event with what the adapter did, the active layers
  and LEDs, and a field for sending command bytes to the keyboard.
* **Import / Export** of the TOML settings file, **Save / Revert**.

Until the firmware has its configuration interface (milestone 4), the window
works with a **simulated adapter**: the adapter's real logic (`tdv-core`)
running in the app, with a pretend keyboard and computer. On the Monitor
page you can press keys on the drawing (hold for held keys) and watch layers,
LEDs and Caps Lock respond. Adapters on USB are listed; an adapter with
today's firmware is shown as having no configuration interface.

Run it (Rust 1.89 or later):

```sh
cd adapter/rust
cargo run --release -p tdv-gui
```

`tdv-gui --snapshot DIR` draws each page to PNG files without opening a
window, and first checks clicking and holding keys with simulated pointer
input; the screenshots here come from it. On Linux, using a real adapter
without root needs the udev rule in the man page.

| | |
|---|---|
| ![Layer 1, dark](tdv-gui/screenshots/keys-layer1.png) | ![Monitor](tdv-gui/screenshots/monitor.png) |

The crates:

* `tdv-core` (no_std, for the firmware too): keys (generated from
  `firmware/keymap.csv` by `adapter/tools/make_keymap.py`), the action syntax,
  settings, the protocol ([docs/config-protocol.md](../../docs/config-protocol.md))
  and the adapter's logic: layers, LEDs, options, requests. `cargo test -p
  tdv-core --features std` runs its tests.
* `tdv-gui`: the window.
* `tdv-fw`: the firmware; builds on its own, for the Pico (see below).

## Milestone 1: sniffer (`tdv-fw`)

Same job as the CircuitPython sniffer (`../code.py`), written with
[Embassy](https://embassy.dev):

* receives from the keyboard on GP1 (UART0, 2400 baud) and prints each byte on
  a USB serial port, with the time since the previous byte and a decoding
  (press / release / special column);
* sends hex bytes typed on the serial port to the keyboard on GP4 (UART1,
  600 baud), e.g. `20` (reset), `24` (beep), `32` / `33` (Caps LED);
* `baud 2400` / `baud 4800` sets the speed it receives at; send `3a` first
  to switch a keyboard with the new ROM to 4800 (`3b` back);
* `boot` restarts the Pico into the UF2 bootloader, so you don't need to
  unplug it and hold BOOTSEL for the next version;
* the Pico's LED toggles for each burst received.

It shows up as *TDV 2200 keyboard adapter (sniffer)*, USB ID 1209:0001
(the pid.codes test ID, until the plan's later milestones).

### Trying it without building

1. Hold BOOTSEL while plugging in the Pico; it appears as the `RPI-RP2` drive.
2. Copy [`dist/tdv-fw-sniffer.uf2`](dist/tdv-fw-sniffer.uf2) onto it.
3. Open the serial port, e.g. on a Mac `screen /dev/tty.usbmodem*` (quit with
   Ctrl-A K), and press keys. Type `20` + Enter: you should get `00 60` back.

To go back to CircuitPython, type `boot` and copy the CircuitPython UF2 onto
the drive; the files on the CIRCUITPY drive are kept.

### Building

On a Mac (or Linux, Windows), with [rustup](https://rustup.rs):

```sh
rustup target add thumbv6m-none-eabi
cargo install elf2uf2-rs        # or use tools/elf2uf2.py below
cd adapter/rust/tdv-fw
cargo build --release
```

Flashing: put the Pico in the bootloader (BOOTSEL, or `boot` on the serial
port), then `cargo run --release`, which builds and copies the UF2 via
`elf2uf2-rs -d`. Without `elf2uf2-rs`:

```sh
python3 ../tools/elf2uf2.py target/thumbv6m-none-eabi/release/tdv-fw tdv-fw.uf2
```

and copy `tdv-fw.uf2` to the `RPI-RP2` drive.

Notes:

* Flash layout in `memory.x`: the last 64 KB are kept free for the saved
  configuration (milestone 5).
* A panic restarts the Pico rather than hanging.

## Debugging with a Raspberry Pi

A Raspberry Pi 2, 3 or 4 can act as the SWD debug probe (not a Pi 5: its
GPIO pins work differently). Tested setup: a Pi 3 Model B.

### Wiring

The Pico's SWD pins are the three at the end opposite the USB connector
(solder a 3-pin header there if it has none). Plain jumper wires, Pi to Pico:

| Raspberry Pi header | Pico |
|---|---|
| pin 18 (GPIO 24) | SWDIO |
| pin 22 (GPIO 25) | SWCLK |
| pin 20 (GND) | GND (the middle SWD pin) |

Don't connect any power wire: the Pico stays powered from its own USB cable.
Keep the wires short (under ~20 cm).

### On the Pi (once)

Raspberry Pi OS:

```sh
sudo apt install openocd
```

Copy [`tools/pi-swd.cfg`](tools/pi-swd.cfg) to the Pi and check the
connection:

```sh
openocd -f pi-swd.cfg -f target/rp2040.cfg
```

It should report two cores (`rp2040.core0`, `rp2040.core1`) and
`Listening on port 3333 for gdb connections`. Ctrl-C stops it. If it says
it can't open `/dev/gpiomem`, run it with `sudo` or add your user to the
`gpio` group.

### Flashing from the Mac

With ssh access to the Pi set up:

```sh
cd adapter/rust
cargo build --release --manifest-path tdv-fw/Cargo.toml
TDV_PI=pi@raspberrypi.local tools/flash-via-pi.sh tdv-fw/target/thumbv6m-none-eabi/release/tdv-fw
```

The script copies the firmware to the Pi, writes it to the Pico's flash,
checks it, and restarts the Pico. You don't need BOOTSEL.

### Debugging with gdb

Leave `openocd -f pi-swd.cfg -f target/rp2040.cfg` running on the Pi. On the
Mac (`brew install arm-none-eabi-gdb`):

```sh
arm-none-eabi-gdb tdv-fw/target/thumbv6m-none-eabi/release/tdv-fw
(gdb) target extended-remote raspberrypi.local:3333
(gdb) load
(gdb) monitor reset halt
(gdb) break main
(gdb) continue
```

The release build keeps debug information (`debug = 2`), so source lines
and variables show up. With optimisation on, some variables are
`<optimized out>`.
