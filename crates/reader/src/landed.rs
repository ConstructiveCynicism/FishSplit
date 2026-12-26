//! Fish that have come out of the water, whether or not they are then picked up.
//!
//! A catch only reaches the inventory when Hornet picks the fish up, and a runner leaves the
//! ones already in the journal lying. This counts them as they land.
//!
//! From Silksong 1.1.33404's files (its PlayMaker.dll, and the state machines of the lure and
//! of the "Reelbug Enemy" object); not yet watched in a running game. On a bite the lure draws
//! a fish. Once it is hooked the lure spawns a "Reelbug Enemy", whose "Control" state machine
//! takes that fish's animations into its own variables and waits in "Reeling" while Hornet
//! reels it in. When the lure sends it CATCH it leaves the water: "Can Pick Up?", "Catch", and
//! on into flopping about on the ground.
//!
//! **The fish on the line is never read.** Which fish it is stays unread - by this file or any
//! other - until its state machine has left the states that come before CATCH: a tracker that
//! knew the fish while it could still be let go would be telling the runner what to reel in.
//! Until then only the state's name is read, and the names of the variables, never a value.
//!
//! Every enabled state machine is in the static `PlayMakerFSM.fsmList`. A fish's is the one
//! named "Control" with a string variable "Animation Reel", and that variable is what tells
//! the fish apart (`fish_data::Fish::reel`).

use alloc::{collections::BTreeMap, vec::Vec};

use asr::{
    Address,
    game_engine::unity::{
        ListOffsets,
        mono::{Image, UnityPointer},
    },
};
use fish_data::FISH_COUNT;

use crate::game::Game;

/// A scene has a few thousand state machines; a list claiming more is a bad read.
const MAX_FSMS: usize = 16384;
/// The fish's state machine has a dozen string variables.
const MAX_STRINGS: usize = 64;
/// The longest state, variable and animation names are under thirty characters.
const MAX_NAME: usize = 48;
/// Failed reads in a row (ten seconds of them) before the log is told.
const STUCK: u32 = 200;

/// Every state of the fish's state machine that comes before CATCH, but "Init", in which it
/// waits to be spawned: the ones it can be in while the fish is on the line.
const ON_THE_LINE: [&str; 26] = [
    "Start Reel",
    "Get Params",
    "Break Type",
    "Break Normal",
    "Break Cold",
    "Break Bone",
    "Break Rock",
    "Break Lava",
    "Break Moss",
    "Break Wood",
    "Break Shard",
    "Junk Hit Audio",
    "Collider Type",
    "Round",
    "Standard",
    "Coral Collider",
    "Collider Item",
    "Collider Currency",
    "Junk Collider",
    "Check Size",
    "Small",
    "Medium",
    "Large",
    "Poison?",
    "Needolin?",
    "Reeling",
];
/// States it can be sent to from anywhere, the line included, without having been caught.
const NOT_A_CATCH: [&str; 8] = [
    "Init",
    "Recycle",
    "Splash In",
    "Hazard Death",
    "Hazard Death Sfx",
    "Memory Pause",
    "Memory Fade",
    "Fail",
];

/// Where PlayMaker keeps what is read here, from the start of each object.
#[derive(Clone, Copy)]
struct Fields {
    /// `PlayMakerFSM.fsm`.
    fsm: u32,
    /// `Fsm.name`, `Fsm.activeStateName`, `Fsm.variables`.
    name: u32,
    state: u32,
    variables: u32,
    /// `FsmVariables.stringVariables`.
    strings: u32,
    /// `NamedVariable.name`, `FsmString.value`.
    variable: u32,
    value: u32,
}

/// One fish's state machine.
struct Line {
    /// Its `Fsm`.
    fsm: Address,
    /// Its "Animation Reel" variable.
    reel: Address,
    /// Seen in a state before CATCH, and not out of the water since.
    on: bool,
}

pub struct Landed {
    list: UnityPointer<1>,
    image: Option<Image>,
    fields: Option<Fields>,
    offsets: Option<ListOffsets>,
    /// The list as it was last read, and what each state machine in it is: `None` for one that
    /// is not a fish's. Only holds those still in the list, which are therefore not freed, so
    /// an address cannot have come to be another state machine's.
    listed: Vec<u64>,
    known: BTreeMap<u64, Option<Line>>,
    counts: [u32; FISH_COUNT],
    failed: u32,
}

impl Landed {
    pub fn new() -> Self {
        Self {
            list: UnityPointer::new("PlayMakerFSM", 0, &["fsmList"]),
            image: None,
            fields: None,
            offsets: None,
            listed: Vec::new(),
            known: BTreeMap::new(),
            counts: [0; FISH_COUNT],
            failed: 0,
        }
    }

    /// How many of each fish have been seen landing since the reader started. `None` until the
    /// state machines can be read at all.
    pub fn read(&mut self, game: &Game) -> Option<[u32; FISH_COUNT]> {
        if self.look(game).is_none() {
            self.failed = self.failed.saturating_add(1);
            if self.failed == STUCK {
                asr::print_message(
                    "cannot read the game's state machines; fish left lying will not be counted",
                );
            }
            // What was known may be of state machines since freed.
            self.listed.clear();
            self.known.clear();
            return None;
        }
        self.failed = 0;
        Some(self.counts)
    }

    /// Forgets the state machines, as on leaving a save. The counts go on: the app only looks
    /// at how they rise.
    pub fn forget(&mut self) {
        self.listed.clear();
        self.known.clear();
    }

    fn look(&mut self, game: &Game) -> Option<()> {
        let (process, module) = (game.process, &game.module);
        if self.image.is_none() {
            self.image = module.get_image(process, "PlayMaker");
        }
        let image = self.image?;
        if self.fields.is_none() {
            self.fields = fields(game, &image);
        }
        let fields = self.fields?;
        let at = self.list.deref_offsets(process, module, &image).ok()?;
        if self.offsets.is_none() {
            self.offsets = module.get_list_offsets(process, at);
        }
        let list = module.read_reference_list::<MAX_FSMS>(process, self.offsets?, at).ok()?;

        // Mostly nothing was enabled or disabled since the last look.
        if !list.iter().map(|at| at.value()).eq(self.listed.iter().copied()) {
            let mut known = BTreeMap::new();
            for at in list.iter().filter(|at| !at.is_null()) {
                let what = match self.known.remove(&at.value()) {
                    Some(what) => what,
                    // One that could not be read is not remembered as "not a fish's".
                    None => match classify(game, fields, *at) {
                        Some(what) => what,
                        None => continue,
                    },
                };
                known.insert(at.value(), what);
            }
            self.known = known;
            self.listed = list.iter().map(|at| at.value()).collect();
        }

        for line in self.known.values_mut().flatten() {
            let Ok(state) = module.read_string::<MAX_NAME>(process, line.fsm + fields.state) else {
                continue;
            };
            let is = |names: &[&str]| names.iter().any(|name| state.matches_str(name));
            if is(&ON_THE_LINE) {
                line.on = true;
            } else if is(&NOT_A_CATCH) {
                line.on = false;
            } else if line.on {
                // Out of the water. Only now is the fish read.
                line.on = false;
                let reel = module.read_string::<MAX_NAME>(process, line.reel + fields.value);
                let fish = reel
                    .ok()
                    .and_then(|reel| alloc::string::String::from_utf16(reel.as_slice()).ok())
                    .and_then(|reel| fish_data::index_of_reel(&reel));
                // Junk, rosaries and the like are caught the same way and are no fish.
                if let Some(fish) = fish {
                    self.counts[fish] = self.counts[fish].saturating_add(1);
                }
            }
        }
        Some(())
    }
}

fn fields(game: &Game, image: &Image) -> Option<Fields> {
    let (process, module) = (game.process, &game.module);
    let offset = |class: &str, field: &str| {
        image.get_class(process, module, class)?.get_field_offset(process, module, field)
    };
    Some(Fields {
        fsm: offset("PlayMakerFSM", "fsm")?,
        name: offset("HutongGames.PlayMaker.Fsm", "name")?,
        state: offset("HutongGames.PlayMaker.Fsm", "activeStateName")?,
        variables: offset("HutongGames.PlayMaker.Fsm", "variables")?,
        strings: offset("HutongGames.PlayMaker.FsmVariables", "stringVariables")?,
        variable: offset("HutongGames.PlayMaker.NamedVariable", "name")?,
        value: offset("HutongGames.PlayMaker.FsmString", "value")?,
    })
}

/// Whether the state machine at `at` is a fish's. The outer `None` is that it could not be
/// read. Names only: no variable's value is read here.
fn classify(game: &Game, fields: Fields, at: Address) -> Option<Option<Line>> {
    let (process, module) = (game.process, &game.module);
    let pointer = |at: Address| process.read_pointer(at, module.get_pointer_size()).ok();
    let fsm = pointer(at + fields.fsm)?;
    if fsm.is_null() {
        return Some(None);
    }
    // A name too long to be "Control" fails to read, and is not it either.
    let named = |at: Address, name: &str| {
        module.read_string::<MAX_NAME>(process, at).is_ok_and(|n| n.matches_str(name))
    };
    if !named(fsm + fields.name, "Control") {
        return Some(None);
    }
    let variables = pointer(fsm + fields.variables)?;
    if variables.is_null() {
        return Some(None);
    }
    let strings =
        module.read_reference_array::<MAX_STRINGS>(process, variables + fields.strings).ok();
    let reel = strings.and_then(|strings| {
        strings
            .into_iter()
            .find(|&var| !var.is_null() && named(var + fields.variable, "Animation Reel"))
    });
    Some(reel.map(|reel| Line { fsm, reel, on: false }))
}
