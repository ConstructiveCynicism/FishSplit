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
mod landed;
mod report;
mod rod;

use asr::future::next_tick;
use fish_data::protocol::{
    STATUS_ATTACHED, STATUS_ATTACHING, STATUS_MENU, STATUS_UNMAPPED, STATUS_WAITING, hello,
};

use crate::{game::Game, landed::Landed, report::Report, rod::Rod};

#[global_allocator]
static ALLOC: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

asr::async_main!(stable);
asr::panic_handler!();

/// Catches change a few times a minute; this is plenty and keeps the reads cheap.
const TICKS_PER_SECOND: f64 = 20.0;
/// Failed reads of the rod in a row before it is given up as unreadable: a single one happens
/// while the game is replacing its data, and must not make the pools flash up.
const ROD_GIVES_UP: u32 = 40;
/// Failed reads in a row (ten seconds of them) before the log is told what cannot be read. The
/// game's start takes a few, with nothing wrong.
const STUCK: u32 = 200;

async fn main() {
    asr::set_tick_rate(TICKS_PER_SECOND);
    asr::timer::set_variable(fish_data::protocol::KEY_HELLO, &hello());

    let mut report = Report::new();
    // Outside a save - on the menu, or with the game closed - the scene, the rod and the catches
    // are left as last reported, so the tally stands until a save is entered.
    loop {
        report.status(STATUS_WAITING);
        report.save(None);
        report.casting(None);
        report.paused(None);

        let process = game::wait_attach_process().await;
        report.status(STATUS_ATTACHING);
        process
            .until_closes(async {
                let game = Game::wait_attach(&process).await;
                let mut fish = fish::Catches::new();
                let mut rod = (Rod::new(), 0);
                let mut landed = Landed::new();
                let mut playing = false;
                // After a game update that moved one of these the tracker would sit on
                // "attaching" for good; the log should at least name which.
                let mut stuck = 0u32;
                let mut stuck_on = |what: Option<&str>| match what {
                    Some(what) => {
                        stuck = stuck.saturating_add(1);
                        if stuck == STUCK {
                            asr::print_message(&alloc::format!(
                                "cannot read {what}; a game update may have moved it"
                            ));
                        }
                    }
                    None => stuck = 0,
                };
                loop {
                    match game.in_save() {
                        Some(true) => {
                            if !playing {
                                match game.save() {
                                    Some(save) => {
                                        playing = true;
                                        report.save(Some(save));
                                    }
                                    None => stuck_on(Some("the save slot or the play time")),
                                }
                            }
                            if playing {
                                stuck_on(None);
                                report_play(&mut report, &game, &mut fish, &mut rod, &mut landed);
                            }
                        }
                        Some(false) => {
                            stuck_on(None);
                            playing = false;
                            fish.forget();
                            landed.forget();
                            report.save(None);
                            report.status(STATUS_MENU);
                            report.casting(None);
                            report.paused(None);
                        }
                        // The GameManager is missing for a moment; nothing is known to have changed.
                        None => stuck_on(Some("the game's state or the scene's name")),
                    }
                    next_tick().await;
                }
            })
            .await;
    }
}

fn report_play(
    report: &mut Report,
    game: &Game,
    fish: &mut fish::Catches,
    (rod, rod_failed): &mut (Rod, u32),
    landed: &mut Landed,
) {
    let scene = game.scene_name().unwrap_or_default();
    let caught = fish.read(game, &scene);
    let equipped = rod.equipped(game);
    let lure = game.lure();
    let landed = landed.read(game);
    // The save was left while it was being read: what came back is not the save's, and would
    // stand for as long as the menu is up.
    if game.in_save() != Some(true) {
        return;
    }
    // The rod goes out before the scene: the app shows a scene's pools only with the rod
    // equipped, and may repaint between the two variables. In the other order it could pair
    // the new scene with the rod as it was.
    *rod_failed = if equipped.is_some() { 0 } else { rod_failed.saturating_add(1) };
    if equipped.is_some() || *rod_failed == ROD_GIVES_UP {
        report.rod(equipped);
    }
    // A read that failed leaves the last lure standing.
    if let Some(lure) = lure {
        report.lure(lure);
    }
    report.scene(&scene);
    // Before the status: "attached" without catches is drawn as a fault.
    report.caught(caught.as_ref());
    report.status(if fish::MAPPED { STATUS_ATTACHED } else { STATUS_UNMAPPED });
    // Before the line: the app times the line only while the game's own time runs.
    report.paused(game.paused());
    report.casting(game.casting());
    // Not being able to read these leaves the count as it stood.
    if let Some(landed) = landed {
        report.landed(&landed);
    }
}
