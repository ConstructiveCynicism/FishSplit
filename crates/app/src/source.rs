//! Where catches come from: the memory reader running in LiveSplit's auto splitting runtime,
//! or (`--demo`) a loop that makes them up so the window can be worked on without the game.

use std::{fmt, sync::Arc, thread, time::Duration};

use fish_data::{FISH, FISH_COUNT};
use livesplit_auto_splitting::{Config, LogLevel, Runtime, Timer, TimerState, time};

use crate::state::{Link, Shared};

/// Called after the shared state changes, to get the window repainted.
pub type Notify = Arc<dyn Fn() + Send + Sync>;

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

/// Runs the reader on its own thread for the life of the process.
pub fn spawn_reader(wasm: Vec<u8>, shared: Shared, notify: Notify) {
    thread::Builder::new()
        .name("reader".into())
        .spawn(move || {
            if let Err(why) = run_reader(&wasm, &shared, &notify) {
                shared.lock().unwrap().fail(why);
                notify();
            }
        })
        .expect("spawning the reader thread");
}

fn run_reader(wasm: &[u8], shared: &Shared, notify: &Notify) -> Result<(), String> {
    let runtime = Runtime::new(Config::default()).map_err(|e| format!("runtime: {e}"))?;
    let compiled = runtime.compile(wasm).map_err(|e| format!("compiling the reader: {e}"))?;
    let sink = Sink { shared: shared.clone(), notify: notify.clone() };
    let reader =
        compiled.instantiate(sink, None, None).map_err(|e| format!("starting the reader: {e}"))?;
    loop {
        reader.lock().update().map_err(|e| format!("the reader stopped: {e:?}"))?;
        thread::sleep(reader.tick_rate());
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
                    t.caught = Some(counts);
                }
                notify();
                step += 1;
                thread::sleep(Duration::from_millis(1500));
            }
        })
        .expect("spawning the demo thread");
}
