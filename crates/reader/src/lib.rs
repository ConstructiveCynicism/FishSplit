//! The memory reader: a wasm module for LiveSplit's Auto Splitting Runtime.
//!
//! The app embeds this module and runs it in the same runtime LiveSplit uses, which is what
//! gives one implementation of process attach, memory reads and Mono class lookup on Windows,
//! Linux and macOS. The runtime is a sandbox: this code can read the game's memory and set
//! string variables, nothing else. What it sets is described in `fish_data::protocol`.

#![no_std]

extern crate alloc;

mod fish;
mod game;
mod report;

use asr::future::next_tick;
use fish_data::protocol::{
    STATUS_ATTACHED, STATUS_ATTACHING, STATUS_UNMAPPED, STATUS_WAITING, hello,
};

use crate::{game::Game, report::Report};

#[global_allocator]
static ALLOC: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

asr::async_main!(stable);
asr::panic_handler!();

/// Catches change a few times a minute; this is plenty and keeps the reads cheap.
const TICKS_PER_SECOND: f64 = 20.0;

async fn main() {
    asr::set_tick_rate(TICKS_PER_SECOND);
    asr::timer::set_variable(fish_data::protocol::KEY_HELLO, &hello());

    let mut report = Report::new();
    loop {
        report.status(STATUS_WAITING);
        report.scene("");
        report.caught(None);
        report.casting(None);

        let process = game::wait_attach_process().await;
        report.status(STATUS_ATTACHING);
        process
            .until_closes(async {
                let game = Game::wait_attach(&process).await;
                let mut fish = fish::Catches::new();
                loop {
                    let scene = game.scene_name().unwrap_or_default();
                    report.scene(&scene);
                    let caught = fish.read(&game, &scene);
                    report.status(if fish::MAPPED { STATUS_ATTACHED } else { STATUS_UNMAPPED });
                    report.caught(caught.as_ref());
                    report.casting(game.casting());
                    next_tick().await;
                }
            })
            .await;
    }
}
