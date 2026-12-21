# FishSplit

A stream-friendly program for tracking fish in Hollow Knight Silksong.

## Features
- Access the settings by right clicking on the top status bar
- All fish groups, and their respective room codes are saved in program. The program will automatically highlight available fish, or you can change the program to only show catchable fish
- Casts, cast time, dupes, catches, are all tracked automatically through memory reading. Linux and Windows tested, Mac untested.
- Fully customizable UI (some tips below)

## Tips
`Display ->  Show Groups -> Single` - This will show only the current rooms fish
`Counters -> Rare` - Shift click will mark certain fish, useful for tracking specific catches.
`Group` - You can turn off any groups not visited in the run, hovering a group displays the room codes of each group 
`Display -> Hide Program While Linecaster is Unequipped` - Hides all UI without fishing rod
`Display -> Background Transparency` - you can set the background to be semi transparent, which helps with displaying it on stream clearly

### Status Dot
Green = linecaster equipped, memory connected
Blue = linecaster unequipped, memory connected
Yellow = not in a save, memory connected
Red = memory disconnected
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

Hollow Knight: Silksong and the fish artwork are © Team Cherry.
