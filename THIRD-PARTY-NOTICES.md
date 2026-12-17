# Third-party notices

Silksong Fish Tally's own code is MIT licensed (`LICENSE`). It is built on, and refers to, the
work below. None of these projects endorse this tool.

## Code that ships in the release

| Component | Used for | License | Copyright |
| --- | --- | --- | --- |
| [asr](https://github.com/LiveSplit/asr) | The memory reader is written against it: process attach, memory reads, Unity/Mono class and field lookup | MIT OR Apache-2.0 | Christopher Serr and contributors |
| [livesplit-auto-splitting](https://github.com/LiveSplit/livesplit-core/tree/master/crates/livesplit-auto-splitting) | The sandboxed runtime the reader runs in | MIT OR Apache-2.0 | Christopher Serr and contributors |
| [livesplit-hotkey](https://github.com/LiveSplit/livesplit-core/tree/master/crates/livesplit-hotkey) | Global hotkeys | MIT OR Apache-2.0 | Christopher Serr and contributors |
| [Wasmtime](https://github.com/bytecodealliance/wasmtime) | WebAssembly engine inside the runtime | Apache-2.0 WITH LLVM-exception | The Bytecode Alliance |
| [egui / eframe](https://github.com/emilk/egui) | The window | MIT OR Apache-2.0 | Emil Ernerfeldt and contributors |
| [fontdb](https://github.com/RazrFalcon/fontdb) | Finding the fonts installed on the system | MIT | Yevhenii Reizner |
| Fonts bundled by egui: Ubuntu-Light, Hack, NotoEmoji, emoji-icon-font | Text | Ubuntu Font Licence 1.0, MIT, SIL OFL 1.1, MIT | Their respective authors |

The remaining Rust crates in `Cargo.lock` are under MIT, Apache-2.0, Zlib, Unicode-3.0 or
equivalent permissive licenses; `cargo tree --format "{p} {l}"` lists each with its license.

## Work this tool follows but does not ship

- **[silksong-autosplit-wasm](https://github.com/AlexKnauth/silksong-autosplit-wasm)** - MIT,
  Copyright (c) 2025 Alex Knauth. The process names, the `GameManager._instance` root and the
  field names in `crates/reader/src/game.rs` follow this auto splitter.
- **The HKSR (Hollow Knight speedrunning) community** datamined what `data/fish.toml` holds:
  fish names, code names, pool groups, chances and scenes.
- **The Pokémon tracker on speedrun.com** that prompted this tool is a reference for the idea
  only. No code, assets or data from it are used here, and none may be added.

## The game

Hollow Knight: Silksong, its names, text and artwork are the property of Team Cherry. This is an
unofficial fan tool, not affiliated with or endorsed by Team Cherry.

The fish pictures in `assets/icons` and the tracker's icon (`assets/app-icon.*`, the Linecaster) are
artwork from the game, © Team Cherry, included so the tool can show each fish. They are not covered by this repository's MIT license. No other game
files (code, data, audio) are distributed here.
