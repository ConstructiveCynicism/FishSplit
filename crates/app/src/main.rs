//! Silksong Fish Tally: a window of the journal's 60 fish, lit as they are caught.

// No console window behind the tracker on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod color;
mod config;
mod fonts;
mod hotkeys;
mod icons;
mod logfile;
mod source;
mod state;
mod ui;
mod view;

use std::{path::PathBuf, process::ExitCode};

/// The memory reader, built for wasm by build.rs.
const READER_WASM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/reader.wasm"));

/// "0.1.0", or "0.1.0-ci.42+abc1234" for a CI test build (see .github/workflows/ci.yml).
pub const VERSION: &str = match option_env!("FISHTALLY_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

const USAGE: &str = "\
Usage: SilksongFishTally [OPTIONS]

  --demo            Made-up catches instead of reading the game (for working on the window)
  --reader <FILE>   Run this reader .wasm instead of the built-in one
  --settings        Start with the Settings window open
  --version         Print the version
  --help            Print this";

pub enum Source {
    Game(Vec<u8>),
    Demo,
}

fn main() -> ExitCode {
    let mut source = Source::Game(READER_WASM.to_vec());
    let mut settings_open = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => source = Source::Demo,
            "--settings" => settings_open = true,
            "--reader" => {
                let Some(path) = args.next().map(PathBuf::from) else {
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
                println!("{VERSION}");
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
    logfile::write(&format!("Silksong Fish Tally {VERSION}"));
    match ui::run(source, settings_open) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            logfile::write(&e);
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
