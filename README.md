# Silksong Fish Tally

A stream-friendly window of the 60 fish in Hollow Knight: Silksong's journal, for speedruns that catch them all. It reads the running game, so the grid fills in by itself as fish are caught.

> **Status: reads catches on Windows.** Catches, the room you are in and the fish pictures all come from the game; checked against Silksong 1.1.33404 on Windows. Linux and macOS builds use the same reader but have not been run against the game yet. No release has been tagged. See `CHANGELOG.md`.

## What it shows
- One square cell per fish, in journal order. The cell's colour is its state: not caught, caught, or **not caught and catchable in the room you are standing in**.
- `AVAILABLE` (fish you still need that this room can give), `CAUGHT` (fish this room can give that you already have) and `TOTAL` (everything caught so far, out of 60).
- All 60, the fish of the room you are in, only the groups you tick, or one group at a time. Groups are the game's own pool groups ("Greymoor Low", "Bay Kelp Deep"): pools that share a table of fish.

## Customising
The window is always exactly the size of its cells: set cells per row for a fixed shape, or leave it on fit-to-window and drag the window to the width you want - it snaps to a whole number of cells.

Right-click anywhere in the window, or click the dot in the top left, for `Settings` (its own window). It has cell size, cells per row, gap, every colour (cells, counter text, headings, and the window background - pick a flat colour to key out in OBS), the font (any font installed on your system) and text sizes, group headings, hide-once-caught, and always-on-top. Everything is saved to `config.toml`.

The dot in the top left is green while the game is connected and red while it is not. The room name beside it and the counts can each be turned off; there is no other status text. What the tool is doing goes to `SilksongFishTally.log` beside the settings file (paths are under `About` in Settings) - send that file when reporting a problem.

### Fish pictures
Pictures are built in (`assets/icons`): the game's own drawing of each fish, from the catch board. To use your own, put a PNG named after the fish (`Spindlefin.png`, or the code name `Spindle.png`) in the `icons` folder shown in Settings and restart.

### Hotkeys
Global, so they work while the game has focus. None are bound until you set them in Settings: all 60 / groups, next group, previous group, hide caught, clear click-marks, reset the cast counter, and one per group. Keys are typed by name: `F5`, `Numpad1`, `KeyG`, `Ctrl+Shift+KeyG`.

## Platforms
One self-contained executable each for Windows, Linux and macOS, from the [releases](https://github.com/ConstructiveCynicism/Silksong-FishTally/releases) page.

- **Windows** - run the exe. SmartScreen warns on first run because the build is not code-signed.
- **Linux** - `tar -xzf` and run. Reading another process's memory needs `kernel.yama.ptrace_scope=0`, or run the tracker with `sudo`. Global hotkeys read `/dev/input` (be in the `input` group) and fall back to X11.
- **macOS** - `tar -xzf` and run from Terminal. macOS only lets root read another process's memory, so run it with `sudo`; it also asks for Input Monitoring permission for the hotkeys. Gatekeeper warns because the build is not notarised.

The tracker only ever reads the game's memory; it never writes to it and makes no network connections.

## Verifying a download
Every release is built and attested by GitHub Actions; `SECURITY.md` has the `gh attestation verify` and checksum commands.

## Building
`cargo run` with [rustup](https://rustup.rs) installed; `cargo run -- --demo` runs without the game. `CONTRIBUTING.md` has the rest.

## Attribution
- Memory reading is written against [asr](https://github.com/LiveSplit/asr) and runs in [LiveSplit's auto splitting runtime](https://github.com/LiveSplit/livesplit-core); hotkeys are livesplit-hotkey. © Christopher Serr and contributors, MIT/Apache-2.0.
- The game's known memory layout follows [silksong-autosplit-wasm](https://github.com/AlexKnauth/silksong-autosplit-wasm) by Alex Knauth, MIT.
- Fish names, pool groups, chances and rooms were datamined by the HKSR (Hollow Knight speedrunning) community.
- The window is [egui](https://github.com/emilk/egui).

Full notices are in `THIRD-PARTY-NOTICES.md`. Original code is MIT, © ConstructiveCynicism (`LICENSE`).

Hollow Knight: Silksong and the fish artwork are © Team Cherry. This is an unofficial fan tool, not affiliated with or endorsed by Team Cherry.
