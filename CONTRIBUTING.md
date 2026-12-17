## Setting up development environment

Fork the repository on GitHub, then clone your fork:
```sh
git clone https://github.com/yourusername/Silksong-FishTally
```

Building needs [rustup](https://rustup.rs). `rust-toolchain.toml` pins the Rust version and installs the `wasm32-unknown-unknown` target on first use. Windows, macOS and Linux all build the same way; no system packages are needed to build. To run on Linux you need the usual desktop libraries (`libxkbcommon-x11`, OpenGL/EGL), which a desktop install already has.

- `cargo run` builds the memory reader (wasm) and the app, and runs the tracker.
- `cargo run -- --demo` runs it with made-up catches, for working on the window without the game.
- `cargo run --no-default-features` runs the build without memory reading (the `memory` feature of `crates/app`).
- `cargo test` runs the tests. `cargo fmt --all` and `cargo clippy --all-targets -- -D warnings` must be clean; CI checks both.
- `cargo build --release` makes the single self-contained executable the releases ship.

The workspace is three crates:
- `crates/fish-data` - the fish table, generated at build time from `data/fish.toml`, and the reader/app protocol. `no_std`, no dependencies.
- `crates/reader` - the memory reader, a wasm module written against [asr](https://github.com/LiveSplit/asr). Everything that knows about the game's memory lives here.
- `crates/app` - the window, hotkeys and settings. It runs the reader inside LiveSplit's auto splitting runtime and must not read process memory itself.

`data/fish.toml` is generated from the HKSR community's datamined workbook: change `tools/import_sheet.py` (or the workbook) and re-run it.

## LLM/AI Usage

LLM disclosure is preferred but not required if code is human reviewed and verified. Otherwise, mostly/fully AI contributions must be clearly designated as such. Do not send code you don't understand or have copyright over without clearly stating you don't understand it / have copyright.

## Code style

- `cargo fmt` decides formatting (`rustfmt.toml`).
- Comments are welcome where they say why a choice was made. Keep them brief and concise.
- Pointer paths, offsets and code names in the reader are observations of the game, not tuning knobs. A change to one names the game version it was checked against.
- The reader reports "no data" (`None`) when it cannot read something. It never reports zeros as a stand-in: a tracker that shows an empty journal it did not read is worse than one that says it cannot read.
- Settings changes stay additive: a new key with a default, never a changed meaning for an old key.
- The hotkey hook's callback only sends an action and wakes the window. Nothing opens a socket.
- The only game files in the repository are the fish pictures in `assets/icons`. No game code, decompiled source or memory dumps.

Pull requests go against `main`, one change each, with a line under `### unreleased` at the top of `CHANGELOG.md` written for a runner. CI builds every pull request for all three platforms; the artifact it uploads is a test build with `ci.<n>` in its version.

## Copyright/Licensing

All original Silksong Fish Tally code is licensed as MIT and copyrighted to ConstructiveCynicism.

Any code contributions you make thus must either:
- Be derived from an open-source, publicly-licensed codebase, compatible with the MIT License, with proper attributions added to `THIRD-PARTY-NOTICES.md`. Copyright statements should be modified to include the original author.
- Be authored by you, and you are willing to transfer all transferable rights to ConstructiveCynicism, including but not limited to, re-licensing the code, modifying the code, and distributing it in source or binary forms. Note that this transfer is on a nonexclusive basis only and it does not take away your own copyright.

Code from the Pokémon tracker that inspired this tool must not be copied in; it has no license that allows it.
