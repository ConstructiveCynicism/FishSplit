//! How the reader tells the app what it sees.
//!
//! The reader is an auto splitter as far as the runtime is concerned, and an auto splitter's
//! only channel out is `timer::set_variable(key, value)`. So the protocol is a handful of string
//! variables. The reader sets a variable only when its value changes.

use alloc::string::String;
use core::fmt::Write;

use crate::{FISH_COUNT, TABLE_HASH};

/// Bumped when a key's meaning changes. The app refuses a reader that speaks another version.
pub const VERSION: u32 = 2;

/// `"<VERSION>:<TABLE_HASH as hex>"`, set once at start. A reader built from another fish list
/// would report counts for other fish at the same positions; the hash catches that.
pub const KEY_HELLO: &str = "fishsplit.hello";
/// One of the `STATUS_*` values.
pub const KEY_STATUS: &str = "fishsplit.status";
/// Which save is being played, as [`Save::encode`] writes it, `""` while none is. Set on
/// entering a save, before anything read from it.
pub const KEY_SAVE: &str = "fishsplit.save";
/// The scene Hornet is in. Outside a save it keeps its last value.
pub const KEY_SCENE: &str = "fishsplit.scene";
/// Times each fish has been caught: [`FISH_COUNT`] decimal counts joined by commas, in table
/// order. `""` while the reader cannot read them. Outside a save it keeps its last value.
pub const KEY_CAUGHT: &str = "fishsplit.caught";
/// Whether Hornet has the fishing line out: `"1"`, `"0"`, or `""` while that cannot be read.
/// A change from `"0"` to `"1"` is a new cast; the app does the counting.
pub const KEY_CASTING: &str = "fishsplit.casting";
/// Whether the fishing rod is equipped: `"1"`, `"0"`, or `""` while that cannot be read. Outside
/// a save it keeps its last value.
pub const KEY_ROD: &str = "fishsplit.rod";
/// The lure on the line, as the game numbers it ([`crate::Lure`]). Not set until it has been
/// read; after that it keeps its last value.
pub const KEY_LURE: &str = "fishsplit.lure";

/// Whether the game's time is standing still (the pause menu): `"1"`, `"0"`, or `""` while that
/// cannot be read.
pub const KEY_PAUSED: &str = "fishsplit.paused";
/// Fish seen coming out of the water since the reader started, picked up or not: counts as in
/// [`KEY_CAUGHT`]. They only go up; the app counts the steps. Not set until the game's state
/// machines have been read.
pub const KEY_LANDED: &str = "fishsplit.landed";

/// No Silksong process.
pub const STATUS_WAITING: &str = "waiting";
/// A process, but Mono's structures are not resolved yet (the game is still starting).
pub const STATUS_ATTACHING: &str = "attaching";
/// Attached, but no save is being played: the title screen, or on the way to or from it.
pub const STATUS_MENU: &str = "menu";
/// In a save; scene and (once mapped) catches are live.
pub const STATUS_ATTACHED: &str = "attached";
/// Attached, but this build of the reader does not know where the game keeps catches.
pub const STATUS_UNMAPPED: &str = "unmapped";

/// The save being played, as it was when it was entered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Save {
    /// The game's save slot, 1 to 4.
    pub slot: i32,
    /// Just started, rather than resumed: whatever was in the slot before is gone.
    pub new: bool,
}

impl Save {
    /// `"2"`, or `"2:new"`.
    pub fn encode(&self) -> String {
        let mut s = String::new();
        let _ = write!(s, "{}{}", self.slot, if self.new { ":new" } else { "" });
        s
    }

    pub fn decode(value: &str) -> Option<Self> {
        let (slot, new) = match value.strip_suffix(":new") {
            Some(slot) => (slot, true),
            None => (value, false),
        };
        Some(Self { slot: slot.parse().ok()?, new })
    }
}

pub fn hello() -> String {
    let mut s = String::new();
    let _ = write!(s, "{VERSION}:{TABLE_HASH:08x}");
    s
}

pub fn hello_matches(value: &str) -> bool {
    value == hello()
}

/// Also what [`KEY_LANDED`] is written as.
pub fn encode_caught(counts: &[u32; FISH_COUNT]) -> String {
    let mut s = String::with_capacity(FISH_COUNT * 2);
    for (i, c) in counts.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        let _ = write!(s, "{c}");
    }
    s
}

/// `None` for anything but exactly [`FISH_COUNT`] counts: a short or garbled list is no data,
/// not partial data.
pub fn decode_caught(value: &str) -> Option<[u32; FISH_COUNT]> {
    let mut counts = [0u32; FISH_COUNT];
    let mut parts = value.split(',');
    for slot in &mut counts {
        *slot = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caught_round_trips() {
        let mut counts = [0u32; FISH_COUNT];
        counts[0] = 1;
        counts[17] = 12;
        counts[FISH_COUNT - 1] = 3;
        assert_eq!(decode_caught(&encode_caught(&counts)), Some(counts));
    }

    #[test]
    fn save_round_trips() {
        for save in [Save { slot: 2, new: false }, Save { slot: 4, new: true }] {
            assert_eq!(Save::decode(&save.encode()), Some(save));
        }
        assert_eq!(Save::decode(""), None);
    }

    #[test]
    fn caught_rejects_wrong_shapes() {
        let full = encode_caught(&[0; FISH_COUNT]);
        assert_eq!(decode_caught(""), None);
        assert_eq!(decode_caught(&full[2..]), None);
        assert_eq!(decode_caught(&alloc::format!("{full},0")), None);
        assert_eq!(decode_caught(&full.replacen('0', "x", 1)), None);
    }

    #[test]
    fn hello_names_this_table() {
        assert!(hello_matches(&hello()));
        assert!(!hello_matches("1:00000000"));
    }
}
