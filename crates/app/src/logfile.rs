//! The log: a text file beside the settings file, nothing on screen.
//!
//! Each start begins a fresh `SilksongFishTally.log` and keeps the previous run's as
//! `SilksongFishTally.old.log`, so the file a runner is asked to send is short and the run
//! before a crash is not lost.

use std::{
    fs::{self, File},
    io::Write,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::config;

static FILE: OnceLock<Mutex<File>> = OnceLock::new();

pub fn path() -> Option<PathBuf> {
    Some(config::path()?.with_file_name("SilksongFishTally.log"))
}

/// Opens the log. Until this is called (and in tests) [`write`] does nothing.
pub fn init() {
    let Some(path) = path() else { return };
    let _ = fs::create_dir_all(path.parent().unwrap());
    let _ = fs::rename(&path, path.with_extension("old.log"));
    if let Ok(file) = File::create(&path) {
        let _ = FILE.set(Mutex::new(file));
    }
}

/// Appends one line, stamped with the time of day in UTC.
pub fn write(line: &str) {
    let Some(file) = FILE.get() else { return };
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (h, m, s) = (secs / 3600 % 24, secs / 60 % 60, secs % 60);
    let mut file = file.lock().unwrap();
    // Flushed per line: the lines that matter most are the ones just before something broke.
    let _ = writeln!(file, "{h:02}:{m:02}:{s:02}Z  {line}");
    let _ = file.flush();
}
