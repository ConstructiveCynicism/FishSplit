//! FishSplit: a window of the journal's 60 fish, lit as they are caught.

// No console window behind the tracker on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod color;
mod config;
mod fonts;
mod hotkeys;
mod icons;
mod logfile;
#[cfg(feature = "memory")]
mod source;
// Most of it is what the reader reports, which a build without one never hears.
#[cfg_attr(not(feature = "memory"), allow(dead_code))]
mod state;
mod theme;
mod ui;
mod view;

use std::process::ExitCode;

/// Whether this build can read the game at all. Without it the tracker is worked by hand: fish are
/// marked by clicking, casts counted with a hotkey.
const MEMORY: bool = cfg!(feature = "memory");
/// Says so wherever the version is shown, so that the two builds can be told apart.
const BUILD: &str = if MEMORY { "" } else { " (no memory reading)" };

/// The memory reader, built for wasm by build.rs.
#[cfg(feature = "memory")]
const READER_WASM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/reader.wasm"));

/// "0.2.0" from Build.props, or "0.2.0-ci.42+abc1234" for a CI test build (build.rs).
pub const VERSION: &str = env!("FISHSPLIT_VERSION");
/// "2026-12-21": Build.props' date, or the day of the build.
pub const BUILD_DATE: &str = env!("FISHSPLIT_BUILD_DATE");

#[cfg(feature = "memory")]
const USAGE: &str = "\
Usage: FishSplit [OPTIONS]

  --demo            Made-up catches instead of reading the game (for working on the window)
  --reader <FILE>   Run this reader .wasm instead of the built-in one
  --settings        Start with the Settings window open
  --version         Print the version
  --help            Print this";

#[cfg(not(feature = "memory"))]
const USAGE: &str = "\
Usage: FishSplit [OPTIONS]

  --settings        Start with the Settings window open
  --version         Print the version
  --help            Print this";

/// Where catches come from.
pub enum Source {
    #[cfg(feature = "memory")]
    Game(Vec<u8>),
    #[cfg(feature = "memory")]
    Demo,
    /// The runner, clicking.
    #[cfg(not(feature = "memory"))]
    Hand,
}

fn main() -> ExitCode {
    #[cfg(feature = "memory")]
    let mut source = Source::Game(READER_WASM.to_vec());
    #[cfg(not(feature = "memory"))]
    let source = Source::Hand;
    let mut settings_open = false;
    let mut args = std::env::args().skip(1);
    // A `while let`, not a `for`: --reader takes its file from the same iterator. A build
    // without memory reading has no --reader, and clippy would then ask for the `for`.
    #[cfg_attr(not(feature = "memory"), allow(clippy::while_let_on_iterator))]
    while let Some(arg) = args.next() {
        match arg.as_str() {
            #[cfg(feature = "memory")]
            "--demo" => source = Source::Demo,
            "--settings" => settings_open = true,
            #[cfg(feature = "memory")]
            "--reader" => {
                let Some(path) = args.next().map(std::path::PathBuf::from) else {
                    eprintln!("--reader needs a file\n\n{USAGE}");
                    return ExitCode::FAILURE;
                };
                match std::fs::read(&path) {
                    Ok(wasm) => source = Source::Game(wasm),
                    Err(e) => {
                        eprintln!("{}: {e}", path.display());
                        return ExitCode::FAILURE;
                    }
                }
            }
            "--version" => {
                println!("{VERSION}{BUILD}");
                return ExitCode::SUCCESS;
            }
            "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("unknown option {other}\n\n{USAGE}");
                return ExitCode::FAILURE;
            }
        }
    }

    logfile::init();
    logfile::write(&format!("FishSplit {VERSION}{BUILD}"));
    // A crash is written down and nothing more: a message box would take the focus from the
    // game in the middle of a run.
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        logfile::write(&format!("crashed: {panic}"));
        default(panic);
    }));
    match ui::run(source, settings_open) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            logfile::write(&e);
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
