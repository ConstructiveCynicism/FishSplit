//! Where the game keeps which fish have been caught.
//!
//! NOT MAPPED YET. Nothing public documents where Silksong stores journal catches, and this
//! was written without the game's files to hand. Until `read` is filled in, [`MAPPED`] is
//! false, the reader reports `STATUS_UNMAPPED`, and the app says so rather than showing an
//! empty journal as if it were real.
//!
//! What to find out from Assembly-CSharp:
//!   * the field path from `GameManager._instance.playerData` (or a manager singleton) to the
//!     fish records, and its type (`List<T>`, `Dictionary<string, T>`, a named-bool struct...);
//!   * whether a record is keyed by the code name in `fish_data::FISH[i].id` ("Spindle",
//!     "Bone Worm Tiny", ...) or by something else that then needs a column in data/fish.toml;
//!   * whether "caught" is a bool, a count, or a count plus a "seen" flag.
//!
//! asr already has the readers that will be needed: `Module::get_list_offsets` /
//! `read_reference_list`, `get_dictionary_offsets` / `read_dictionary`, `read_string_object`.
//! The auto splitter's `find_collectable` (PlayerData.Collectables, a serialized
//! name -> amount list) is the closest existing example of the shape this is likely to take.

use fish_data::FISH_COUNT;

use crate::game::Game;

/// Flip to true in the same change that makes [`Catches::read`] return real data.
pub const MAPPED: bool = false;

/// Whatever is worth keeping between ticks (resolved offsets, the collection's version counter
/// so an unchanged collection is not re-walked, name -> index matches).
pub struct Catches {}

impl Catches {
    pub fn new() -> Self {
        Self {}
    }

    /// Times each fish has been caught, in table order. `None` when the data cannot be read
    /// right now (no save loaded, pointer path not resolved) - never zeros as a stand-in.
    pub fn read(&mut self, _game: &Game) -> Option<[u32; FISH_COUNT]> {
        None
    }
}
