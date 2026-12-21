# FishSplit

A stream-friendly window of the 60 fish in Hollow Knight: Silksong's journal, for speedruns that catch them all. It reads the running game, so the grid fills in by itself as fish are caught.

> **Status: reads catches on Windows.** Catches, the room you are in and the fish pictures all come from the game; checked against Silksong 1.1.33404 on Windows. Linux and macOS builds use the same reader but have not been run against the game yet. No release has been tagged. See `CHANGELOG.md`.

## What it shows
- One square cell per fish, in journal order. The cell's colour is its state: not caught, caught, or **not caught and catchable in the room you are standing in**.
- `AVAILABLE` (fish you still need that this room can give on the lure you have on: the Lifeblood fish need the Lifeblood lure, lava needs the lava lure), `CAUGHT` (fish this room can give that you already have) and `TOTAL` (everything caught so far, out of 60 or a number you set). `RARE` in Settings lets you Shift+click the fish you call rare: they get a border, and `RARE` counts how many of them you have. `TIME` is the time spent with the line out: always there as a count, or at the end of the run in place of the others, as you choose in Settings.
- A small `x2` on a fish you have caught more than once.
- Every group you have ticked (all 60 fish when they all are), or one group at a time. `Show only the current room` narrows the ticked groups to the ones in the room you are in; a room with none shows no fish. What the tracker says about the room (that view, the highlighted cells, `AVAILABLE` and `CAUGHT`) shows only while the Linecaster is equipped; quitting to the menu leaves it up. Without the Linecaster equipped nothing is shown at all (no fish, counts or dot), unless you turn off `Hide program while Linecaster is unequipped`. On `Single`, entering a room with a different pool while it is equipped switches to that room's groups, all of them if it has several. Groups are the game's own pool groups ("Greymoor Low", "Bay Kelp Deep"): pools that share a table of fish.

## Customising
The window is always exactly the size of its cells: set cells per row for a fixed shape, or leave it on fit-to-window and drag the window to the width you want - it snaps to a whole number of cells.

Right-click anywhere in the window, or click the dot in the top left, for `Settings` (its own window). It has cell size, cells per row, gap, every colour (cells, counter text, headings, and the window background - pick a flat colour to key out in OBS), the font (any font installed on your system) and text sizes, the text outline, the dupe counter, group headings, hide-once-caught, and always-on-top. Everything is saved to `config.toml`.

The dot in the top left is green while you are in a save file, blue while you are in one without the Linecaster equipped, yellow while the game is open but you are not in one, and red while the game is not running, or when the tracker cannot read what you have caught (the log says which). Quitting to the menu leaves the tally as it was: resume the same save and it carries on; load another slot or start a new file and everything resets. The counts beside it can each be turned off. In a narrow window the strip drops the `/60`, then puts the counts on more lines; there is no other status text. What the tool is doing goes to `FishSplit.log` beside the settings file (paths are under `About` in Settings) - send that file when reporting a problem.

`Background transparency` fades out the window's background and the cells behind fish you still need, so whatever is behind the window shows through; at 100% they are gone. `Area theme` gives those cells the colour of the area the fish is in; one found in several of the areas showing takes the area with the most groups for it.

The fish pictures are built in: the game's own drawing of each fish, from the catch board.

### Hotkeys
Global, so they work while the game has focus. None are bound until you set them in Settings: next group, previous group, clear click-marks, add one to the cast counter and reset the cast counter. To set one, click its button and press the key or combination you want (Esc cancels). Number pad keys are separate from the number row. A hotkey also works with other modifier keys held: one set to `F5` still fires while you hold Shift for the game. On Windows they need no administrator rights, unless the game itself is run as administrator; then the tracker has to be too.

## Platforms
One self-contained executable each for Windows, Linux and macOS, from the [releases](https://github.com/ConstructiveCynicism/FishSplit/releases) page.

- **Windows** - run the exe. SmartScreen warns on first run because the build is not code-signed.
- **Linux** - `tar -xzf` and run. Reading another process's memory needs `kernel.yama.ptrace_scope=0`, or run the tracker with `sudo`. Global hotkeys read `/dev/input` (be in the `input` group) and fall back to X11.
- **macOS** - `tar -xzf` and run from Terminal. macOS only lets root read another process's memory, so run it with `sudo`; it also asks for Input Monitoring permission for the hotkeys. Gatekeeper warns because the build is not notarised.

The tracker only ever reads the game's memory; it never writes to it and makes no network connections.

## Verifying a download
Every release is built and attested by GitHub Actions; `SECURITY.md` has the `gh attestation verify` and checksum commands.

## Building
`cargo run` with [rustup](https://rustup.rs) installed; `cargo run -- --demo` runs without the game. `CONTRIBUTING.md` has the rest.

### Without memory reading
`cargo build --release --no-default-features` builds a tracker that cannot read the game: the memory reader is left out of the executable, and it never looks for the game. Click a fish each time you catch it: the first click marks it caught, more add to its `x2`, and each adds a cast. Right-click it to clear it and take those casts back. The hotkey adds casts that caught nothing. Right-click the top strip, or click its dot, for `Settings`. `AVAILABLE`, `CAUGHT` and the current-room view need the game and are not there. Its dot is grey, and `--version` and `About` in Settings say `(no memory reading)`.

## Attribution
- Memory reading is written against [asr](https://github.com/LiveSplit/asr) and runs in [LiveSplit's auto splitting runtime](https://github.com/LiveSplit/livesplit-core); hotkeys are livesplit-hotkey. © Christopher Serr and contributors, MIT/Apache-2.0.
- The game's known memory layout follows [silksong-autosplit-wasm](https://github.com/AlexKnauth/silksong-autosplit-wasm) by Alex Knauth, MIT.
- Fish names, pool groups, chances and rooms were datamined by the HKSR (Hollow Knight speedrunning) community.
- The window is [egui](https://github.com/emilk/egui).

Full notices are in `THIRD-PARTY-NOTICES.md`. Original code is MIT, © ConstructiveCynicism (`LICENSE`).

Hollow Knight: Silksong and the fish artwork are © Team Cherry. This is an unofficial fan tool, not affiliated with or endorsed by Team Cherry.
