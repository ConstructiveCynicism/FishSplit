//! How the reader tells the app what it sees.
//!
//! The reader is an auto splitter as far as the runtime is concerned, and an auto splitter's
//! only channel out is `timer::set_variable(key, value)`. So the protocol is a handful of string
//! variables. The reader sets a variable only when its value changes.

use alloc::string::String;
use core::fmt::Write;

use crate::{FISH_COUNT, TABLE_HASH};

/// Bumped when a key's meaning changes. The app refuses a reader that speaks another version.
pub const VERSION: u32 = 1;

/// `"<VERSION>:<TABLE_HASH as hex>"`, set once at start. A reader built from another fish list
/// would report counts for other fish at the same positions; the hash catches that.
pub const KEY_HELLO: &str = "fishtally.hello";
/// One of the `STATUS_*` values.
pub const KEY_STATUS: &str = "fishtally.status";
/// The scene Hornet is in, `""` on the menu.
pub const KEY_SCENE: &str = "fishtally.scene";
/// Times each fish has been caught: [`FISH_COUNT`] decimal counts joined by commas, in table
/// order. `""` while the reader cannot read them.
pub const KEY_CAUGHT: &str = "fishtally.caught";
/// Whether Hornet has the fishing line out: `"1"`, `"0"`, or `""` while that cannot be read.
/// A change from `"0"` to `"1"` is a new cast; the app does the counting.
pub const KEY_CASTING: &str = "fishtally.casting";

/// No Silksong process.
pub const STATUS_WAITING: &str = "waiting";
/// A process, but Mono's structures are not resolved yet (the game is still starting).
pub const STATUS_ATTACHING: &str = "attaching";
/// Attached; scene and (once mapped) catches are live.
pub const STATUS_ATTACHED: &str = "attached";
/// Attached, but this build of the reader does not know where the game keeps catches.
pub const STATUS_UNMAPPED: &str = "unmapped";

pub fn hello() -> String {
    let mut s = String::new();
    let _ = write!(s, "{VERSION}:{TABLE_HASH:08x}");
    s
}

pub fn hello_matches(value: &str) -> bool {
    value == hello()
}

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
