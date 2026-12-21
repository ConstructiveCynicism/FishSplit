//! Where catches come from: the memory reader running in LiveSplit's auto splitting runtime,
//! or (`--demo`) a loop that makes them up so the window can be worked on without the game.

use std::{fmt, panic, thread, time::Duration};

use fish_data::{FISH, FISH_COUNT};
use livesplit_auto_splitting::{Config, LogLevel, Runtime, Timer, TimerState, time};

use crate::state::{Link, Notify, Shared};

/// The reader is an auto splitter to the runtime, and this is the "timer" it controls. Only
/// variables and log lines mean anything here; there is no timer to start or split.
struct Sink {
    shared: Shared,
    notify: Notify,
}

impl Timer for Sink {
    fn state(&self) -> TimerState {
        TimerState::NotRunning
    }
    fn current_split_index(&self) -> Option<usize> {
        None
    }
    fn segment_splitted(&self, _idx: usize) -> Option<bool> {
        None
    }
    fn start(&mut self) {}
    fn split(&mut self) {}
    fn skip_split(&mut self) {}
    fn undo_split(&mut self) {}
    fn reset(&mut self) {}
    fn set_game_time(&mut self, _time: time::Duration) {}
    fn pause_game_time(&mut self) {}
    fn resume_game_time(&mut self) {}

    fn set_variable(&mut self, key: &str, value: &str) {
        if self.shared.lock().unwrap().set_variable(key, value) {
            (self.notify)();
        }
    }

    fn log_auto_splitter(&mut self, message: fmt::Arguments) {
        self.shared.lock().unwrap().log(format!("reader: {message}"));
    }

    fn log_runtime(&mut self, message: fmt::Arguments, level: LogLevel) {
        if !matches!(level, LogLevel::Trace | LogLevel::Debug) {
            self.shared.lock().unwrap().log(format!("runtime: {message}"));
        }
    }
}

/// How long a reader that stopped is left before it is started again: this, then twice as long
/// each time, up to [`RETRY_MOST`].
const RETRY_FIRST: Duration = Duration::from_secs(5);
const RETRY_MOST: Duration = Duration::from_secs(60);

/// Runs the reader on its own thread for the life of the process.
pub fn spawn_reader(wasm: Vec<u8>, shared: Shared, notify: Notify) {
    thread::Builder::new()
        .name("reader".into())
        .spawn(move || {
            let run = panic::AssertUnwindSafe(|| run_reader(&wasm, &shared, &notify));
            // Without this a crash here would leave the window up with a tally that never
            // changes again and a dot that says all is well.
            let why =
                panic::catch_unwind(run).unwrap_or_else(|_| Some("the reader crashed".into()));
            if let Some(why) = why {
                shared.lock().unwrap().fail(why);
                notify();
            }
        })
        .expect("spawning the reader thread");
}

/// Returns only when the reader cannot go on, with the reason if it has not been given yet.
fn run_reader(wasm: &[u8], shared: &Shared, notify: &Notify) -> Option<String> {
    let runtime = match Runtime::new(Config::default()) {
        Ok(runtime) => runtime,
        Err(e) => return Some(format!("runtime: {e}")),
    };
    let compiled = match runtime.compile(wasm) {
        Ok(compiled) => compiled,
        Err(e) => return Some(format!("compiling the reader: {e}")),
    };
    let mut wait = RETRY_FIRST;
    loop {
        let sink = Sink { shared: shared.clone(), notify: notify.clone() };
        let reader = match compiled.instantiate(sink, None, None) {
            Ok(reader) => reader,
            Err(e) => return Some(format!("starting the reader: {e}")),
        };
        let stopped = loop {
            if let Err(e) = reader.lock().update() {
                break e;
            }
            thread::sleep(reader.tick_rate());
        };
        // The tally stands, as it does when the game closes, and a fresh reader reads it anew.
        let why =
            format!("the reader stopped: {stopped:?}; starting it again in {} s", wait.as_secs());
        shared.lock().unwrap().fail(why);
        notify();
        thread::sleep(wait);
        wait = (wait * 2).min(RETRY_MOST);
        if !shared.lock().unwrap().restart() {
            return None;
        }
    }
}

/// Catches a fish every second and a half and walks through the scenes, forever.
pub fn spawn_demo(shared: Shared, notify: Notify) {
    thread::Builder::new()
        .name("demo".into())
        .spawn(move || {
            let mut counts = [0u32; FISH_COUNT];
            let mut step = 0usize;
            loop {
                {
                    let mut t = shared.lock().unwrap();
                    t.link = Link::Demo;
                    // 37 is coprime to 60, so every fish comes up before any repeats.
                    let fish = (step * 37) % FISH_COUNT;
                    if step > 0 && step.is_multiple_of(FISH_COUNT + 8) {
                        counts = [0; FISH_COUNT];
                    } else if step % (FISH_COUNT + 8) < FISH_COUNT {
                        counts[fish] += 1;
                    }
                    // Stand in the next fish's room, so the "can be caught here" outline shows.
                    let next = ((step + 1) * 37) % FISH_COUNT;
                    t.scene = FISH[next].best_scenes[0].to_owned();
                    t.rod = Some(true);
                    t.caught = Some(counts);
                }
                notify();
                step += 1;
                thread::sleep(Duration::from_millis(1500));
            }
        })
        .expect("spawning the demo thread");
}
