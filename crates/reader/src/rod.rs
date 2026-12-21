//! Whether the fishing rod, the Linecaster tool, is equipped.
//!
//! From Silksong 1.1.33404's Assembly-CSharp (`ToolItemManager.IsToolEquipped`), with the struct
//! layouts as the game's own Mono runtime gives them. `PlayerData.ToolEquips` is a
//! `SerializableNamedList` of every crest by name; the equipped tools are those in the slots of
//! the crest named by `PlayerData.CurrentCrestID`. The game also looks in the two extra slots
//! (`ExtraToolEquips`), but those take blue and yellow tools and the Linecaster is a red one.

use alloc::string::String;

use asr::{Address64, game_engine::unity::mono::UnityPointer};

use crate::{fish::NamedData, game::Game};

const ROD: &str = "Linecaster";

/// The game has 13 crests, of at most 7 slots.
const MAX_CRESTS: usize = 64;
const MAX_SLOTS: usize = 32;
/// Longer than any crest or tool name.
const MAX_NAME: usize = 64;

/// `ToolCrestsData.Data`: IsUnlocked, Slots (a `List<SlotData>`), DisplayNewIndicator.
///
/// Both structs are read as 8-byte fields because each holds a reference, which aligns the
/// struct to 8 bytes: a bool takes the first byte of its field and the rest is padding. Only the
/// references are used here, so the padding is never looked at.
type Crest = [u64; 3];
/// `ToolCrestsData.SlotData`: EquippedTool (a string), IsUnlocked.
type Slot = [u64; 2];
/// `List<T>._items` and `_size`, and where an array's elements start.
const LIST_ITEMS: u64 = 0x10;
const LIST_SIZE: u64 = 0x18;
const ARRAY_ELEMENTS: u64 = 0x20;

pub struct Rod {
    crests: NamedData,
    current: UnityPointer<3>,
}

impl Rod {
    pub fn new() -> Self {
        Self {
            crests: NamedData::new("ToolEquips"),
            current: UnityPointer::new(
                "GameManager",
                0,
                &["_instance", "playerData", "CurrentCrestID"],
            ),
        }
    }

    /// `None` when it cannot be read right now.
    pub fn equipped(&mut self, game: &Game) -> Option<bool> {
        let at = self.current.deref_offsets(game.process, &game.module, &game.image).ok()?;
        let current = game.module.read_string::<MAX_NAME>(game.process, at).ok()?;
        let current = String::from_utf16(current.as_slice()).ok()?;

        let (at, offsets) = self.crests.locate(game)?;
        let crests = game
            .module
            .read_dictionary::<Address64, Crest, MAX_CRESTS>(game.process, offsets, at)
            .ok()?;
        for (name, [_unlocked, slots, _new]) in crests {
            if string(game, name.value())? == current {
                return holds_rod(game, slots);
            }
        }
        // A crest nothing was ever equipped on is not listed.
        Some(false)
    }
}

fn holds_rod(game: &Game, slots: u64) -> Option<bool> {
    if slots == 0 {
        return Some(false);
    }
    let size = game.process.read::<i32>(Address64::new(slots + LIST_SIZE)).ok()?;
    let size = usize::try_from(size).ok().filter(|&size| size <= MAX_SLOTS)?;
    let items = game.process.read::<u64>(Address64::new(slots + LIST_ITEMS)).ok()?;
    for slot in 0..size {
        let at = items + ARRAY_ELEMENTS + (slot * size_of::<Slot>()) as u64;
        let [tool, _unlocked] = game.process.read::<Slot>(Address64::new(at)).ok()?;
        if tool != 0 && string(game, tool)? == ROD {
            return Some(true);
        }
    }
    Some(false)
}

fn string(game: &Game, object: u64) -> Option<String> {
    let text = game
        .module
        .read_string_object::<MAX_NAME>(game.process, Address64::new(object).into())
        .ok()?;
    String::from_utf16(text.as_slice()).ok()
}
