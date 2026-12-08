# Adapter configuration protocol

How `tdv-gui` (and later the `tdv` command-line tool) talk to the adapter.
The message types are in
[`adapter/rust/tdv-core/src/proto.rs`](../adapter/rust/tdv-core/src/proto.rs);
the adapter's side is [`device.rs`](../adapter/rust/tdv-core/src/device.rs),
which the GUI also runs as its simulated adapter.

**Status:** the GUI and the simulated adapter speak it. The firmware doesn't
yet: that is milestone 4 of the [Rust plan](rust-plan.md).

## Transport

- USB vendor-specific interface (class FFh) on the adapter, next to the
  keyboard interfaces, with one bulk OUT and one bulk IN endpoint (64-byte
  packets). USB ID 1209:0001 for now (pid.codes test ID).
- The host writes one request, then reads one response. Only one request is
  outstanding at a time.
- Each message is encoded with [postcard](https://docs.rs/postcard) and
  framed with COBS: the encoded bytes contain no zero, and a zero byte ends
  the message. A frame is at most 16 KB (a full configuration fits).
- A request the adapter can't decode gets `Error(BadRequest)`, so an older
  adapter answers a newer tool instead of hanging.
- `Info.protocol` is raised when a message changes incompatibly (now 1).

## Requests

| Request | Answer | Does |
|---|---|---|
| `Info` | `Info` | Firmware, serial number, unsaved changes, active layers, lit LEDs, the computer's lock LEDs, whether the keyboard ROM has the speed/debounce commands, current baud rate |
| `GetConfig` | `Config` | All settings |
| `SetConfig(Config)` | `Ok` | Replaces all settings (import) |
| `Bind { layer, key, action }` | `Ok` / `Error` | One key's action on one layer |
| `Clear { layer, key }` | `Ok` | Back to the default (layer 0) or falls through (layers 1-3) |
| `SetLed { led, source }` | `Ok` / `Error` | What an LED shows |
| `SetOptions(Options)` | `Ok` | Key click, layer beep, eager presses, 4800 baud |
| `Save` | `Ok` / `Error(Storage)` | Writes the settings to flash |
| `Revert` | `Ok` | Back to what is in flash |
| `Defaults` | `Ok` | The built-in defaults (not saved until `Save`) |
| `Send(bytes)` | `Ok` | Command bytes straight to the keyboard |
| `PollEvents` | `Events` | Key events since the last poll (up to 32), for the monitor |
| `Reboot`, `Bootloader` | `Ok` | Restart, or restart into the UF2 bootloader |

Changes take effect at once; only `Save` makes them survive unplugging.

## Data

- **Keys** are numbered as the keyboard reports them: 00h-7Fh is the matrix
  key (row * 16 + column); 81h-84h are CAPS, CTRL, LOCK and SHIFT, the
  modifier column's bits 1-4. Positions and legends:
  [`tdv-core/src/keys.rs`](../adapter/rust/tdv-core/src/keys.rs), generated
  from `firmware/keymap.csv`.
- **Actions** are written as in the [man page](../adapter/rust/tdv-cli/tdv.1)
  (`F13`, `Ctrl+C`, `LeftAlt`, `Mute`, `Sleep`, `layer:1`, `toggle:2`,
  `text:…`, `seq:…`, `none`) and sent as the `Action` enum: a key usage with
  modifier bits, a consumer (media) usage, a system usage, a layer, up to 32
  characters of text or up to 8 keys in sequence.
- **Bindings** are kept sorted by layer and key, at most 256. A layer-0
  binding equal to the key's default is not stored.
- **LEDs** 0-7 are LEDs 1-8, 8 the Caps LED, 9 the Lock LED.
