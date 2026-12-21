//! Where the game keeps which fish have been caught.
//!
//! Checked against Silksong 1.1.33404 (Unity 6000.0.61f1), from its Assembly-CSharp and a
//! running game. A fish ("Reelbug") is an ordinary inventory item, so there are two records:
//!
//!   * `PlayerData.Collectables` - what Hornet is carrying: item name -> `{ Amount, IsSeenMask,
//!     AmountWhileHidden }`. A catch adds one to `Amount` (to `AmountWhileHidden` while the
//!     inventory is forced bare).
//!   * `PlayerData.ReelbugsDeposited` - what has been handed in at the catch board: item name ->
//!     `{ IsDeposited, HasSeenInRelicBoard }`. Handing in takes every fish out of the
//!     inventory and then marks each kind deposited.
//!
//! Both are a `SerializableNamedList`, whose live data is the `RuntimeData` dictionary (the
//! `savedData` list beside it is only filled when the game saves). The keys are the item
//! names in `fish_data::FISH[i].item`. The game itself counts a fish as collected when it is
//! deposited or the amount carried is above zero (`ReelbugListQuestTarget`), and so does this.

use alloc::{collections::BTreeMap, string::String};

use asr::{
    Address, Address64,
    game_engine::unity::{DictionaryOffsets, mono::UnityPointer},
};
use fish_data::FISH_COUNT;

use crate::game::Game;

/// Whether this build knows where the game keeps catches. While false the reader reports
/// `STATUS_UNMAPPED` instead of `STATUS_ATTACHED`; it is only false in a build whose paths in
/// this file have not been checked against the game.
pub const MAPPED: bool = true;

/// Every kind of item the game has is a few hundred; a dictionary claiming more is a bad read.
const MAX_ITEMS: usize = 1024;
/// The longest fish item name is 27 characters. A longer name is some other item.
const MAX_ITEM_NAME: usize = 48;

/// `CollectableItemsData.Data`: Amount, IsSeenMask, AmountWhileHidden.
type Carried = [i32; 3];
/// `BasicCollectionBoardData.Data`: IsDeposited, HasSeenInRelicBoard (a bool is one byte).
type Board = [u8; 2];

pub struct Catches {
    carried: NamedData,
    deposited: NamedData,
    /// Which fish a key string is, by the string's address. Only holds keys that were in a
    /// dictionary on the last tick: a string still referenced has not been freed, so its
    /// address cannot have come to mean another name.
    names: BTreeMap<u64, Option<usize>>,
    /// What was last reported and the scene it was read in, for [`Catches::hold`].
    last: Option<([u32; FISH_COUNT], String)>,
    /// Reads that have failed in a row.
    failed: u32,
}

/// Failed reads in a row (two seconds of them) before the catches are given up as unreadable. A
/// single one happens while the game is changing a dictionary - at the board above all, which
/// is when [`Catches::hold`] is needed - and must not blank the grid or drop what is held.
const GIVES_UP: u32 = 40;

/// One of PlayerData's `SerializableNamedList` fields.
pub struct NamedData {
    runtime_data: UnityPointer<4>,
    offsets: Option<DictionaryOffsets>,
}

impl NamedData {
    pub fn new(field: &'static str) -> Self {
        Self {
            runtime_data: UnityPointer::new(
                "GameManager",
                0,
                &["_instance", "playerData", field, "RuntimeData"],
            ),
            offsets: None,
        }
    }

    /// Where the reference to the dictionary is stored, and how the dictionary lays out.
    pub fn locate(&mut self, game: &Game) -> Option<(Address, DictionaryOffsets)> {
        let at = self.runtime_data.deref_offsets(game.process, &game.module, &game.image).ok()?;
        if self.offsets.is_none() {
            self.offsets = game.module.get_dictionary_offsets(game.process, at);
        }
        Some((at, self.offsets?))
    }
}

impl Catches {
    pub fn new() -> Self {
        Self {
            carried: NamedData::new("Collectables"),
            deposited: NamedData::new("ReelbugsDeposited"),
            names: BTreeMap::new(),
            last: None,
            failed: 0,
        }
    }

    /// How many of each fish count as caught, in table order: the number carried, or 1 for a
    /// fish that is only on the board. `None` when the data cannot be read right now (no
    /// PlayerData yet, a read that failed) - never zeros as a stand-in.
    pub fn read(&mut self, game: &Game, scene: &str) -> Option<[u32; FISH_COUNT]> {
        let Some(mut counts) = self.read_now(game) else {
            self.failed = self.failed.saturating_add(1);
            if self.failed >= GIVES_UP {
                self.last = None;
            }
            return self.last.as_ref().map(|(last, _)| *last);
        };
        self.failed = 0;
        self.hold(&mut counts, scene);
        self.last = Some((counts, scene.into()));
        Some(counts)
    }

    /// Starts afresh with the next save: what was held must not carry into it, and it may well
    /// open in the scene the last one was left in.
    pub fn forget(&mut self) {
        self.last = None;
        self.failed = 0;
    }

    fn read_now(&mut self, game: &Game) -> Option<[u32; FISH_COUNT]> {
        let (carried_at, carried_offsets) = self.carried.locate(game)?;
        let (board_at, board_offsets) = self.deposited.locate(game)?;
        let carried = game
            .module
            .read_dictionary::<Address64, Carried, MAX_ITEMS>(
                game.process,
                carried_offsets,
                carried_at,
            )
            .ok()?;
        let board = game
            .module
            .read_dictionary::<Address64, Board, MAX_ITEMS>(game.process, board_offsets, board_at)
            .ok()?;

        let mut names = BTreeMap::new();
        let mut counts = [0u32; FISH_COUNT];
        for (key, [amount, _seen, hidden]) in carried {
            if let Some(fish) = self.fish_of(game, key, &mut names) {
                let held = amount.max(0) as u32 + hidden.max(0) as u32;
                counts[fish] = counts[fish].max(held);
            }
        }
        for (key, [deposited, _seen]) in board {
            if let Some(fish) = self.fish_of(game, key, &mut names)
                && deposited != 0
            {
                counts[fish] = counts[fish].max(1);
            }
        }
        self.names = names;
        Some(counts)
    }

    /// The fish a dictionary key names, if it names one. `seen` collects this tick's keys.
    fn fish_of(
        &self,
        game: &Game,
        key: Address64,
        seen: &mut BTreeMap<u64, Option<usize>>,
    ) -> Option<usize> {
        let fish = match self.names.get(&key.value()) {
            Some(&known) => known,
            None => {
                // A name that could not be read is not remembered as "not a fish": the key stays
                // for the rest of the session, and so would the mistake.
                let name = game
                    .module
                    .read_string_object::<MAX_ITEM_NAME>(game.process, key.into())
                    .ok()?;
                String::from_utf16(name.as_slice())
                    .ok()
                    .and_then(|name| fish_data::index_of_item(&name))
            }
        };
        seen.insert(key.value(), fish);
        fish
    }

    /// Handing fish in at the board empties the inventory first and marks them deposited one
    /// at a time as the board animates, so for a moment a caught fish is in neither record.
    /// A fish therefore stays caught until the scene changes, or the save is left
    /// ([`forget`](Self::forget)).
    fn hold(&self, counts: &mut [u32; FISH_COUNT], scene: &str) {
        if let Some((last, last_scene)) = &self.last
            && last_scene == scene
        {
            for (now, before) in counts.iter_mut().zip(last) {
                if *now == 0 {
                    *now = *before;
                }
            }
        }
    }
}
