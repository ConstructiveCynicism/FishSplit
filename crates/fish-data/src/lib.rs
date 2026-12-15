//! The fish Silksong's journal tracks, and the wire format the memory reader reports them in.
//!
//! The table is generated at build time from `data/fish.toml` (see `build.rs`). This crate is
//! `no_std` because the reader is a `wasm32-unknown-unknown` module; the app uses the same
//! crate, so both sides index the same list.

#![no_std]

extern crate alloc;

pub mod protocol;

/// One of the game's pool groups ("Greymoor Low"): the pools that share a table of fish.
/// A fish is usually in several groups.
#[derive(Debug)]
pub struct Group {
    /// Stable key, used in the config file.
    pub id: &'static str,
    /// The group's name in the game data.
    pub name: &'static str,
    /// The scenes with a pool of this group.
    pub scenes: &'static [&'static str],
    /// Indices into [`FISH`] of the fish the group can give, ascending.
    pub fish: &'static [usize],
}

impl Group {
    pub fn in_scene(&self, scene: &str) -> bool {
        self.scenes.contains(&scene)
    }
}

/// What a fish needs on the line before it will bite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rod {
    Any,
    Lifeblood,
    Lava,
    /// Lava pools, plus a few ordinary ones.
    SomewhatLava,
}

#[derive(Debug)]
pub struct Fish {
    /// The game's code name (its "Reelbug" asset). Keys the config file and the pictures.
    pub id: &'static str,
    /// The fish's inventory item, which is what memory and the save file key catches by.
    /// Usually "Reelbug " + the code name, but not always ("Reelbug Gold Spindle").
    pub item: &'static str,
    /// The name the journal shows.
    pub name: &'static str,
    /// The journal's hint for where it lives.
    pub hint: &'static str,
    pub rod: Rod,
    /// The group with the best chance per cast, that chance, and the scenes the group is in.
    pub best_pool: &'static str,
    pub best_chance: f32,
    pub best_scenes: &'static [&'static str],
    /// Every scene the fish can be caught in.
    pub scenes: &'static [&'static str],
}

impl Fish {
    pub fn in_scene(&self, scene: &str) -> bool {
        self.scenes.contains(&scene)
    }
}

include!(concat!(env!("OUT_DIR"), "/table.rs"));

/// Index into [`FISH`] of the fish with this code name.
pub fn index_of(id: &str) -> Option<usize> {
    FISH.iter().position(|f| f.id == id)
}

/// Index into [`FISH`] of the fish with this inventory item name.
pub fn index_of_item(item: &str) -> Option<usize> {
    FISH.iter().position(|f| f.item == item)
}

/// The fish of one group, in journal order, with their indices into [`FISH`].
pub fn fish_in_group(group: usize) -> impl Iterator<Item = (usize, &'static Fish)> {
    GROUPS[group].fish.iter().map(|&i| (i, &FISH[i]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_the_journal() {
        assert_eq!(FISH_COUNT, 60);
        assert_eq!(GROUP_COUNT, 76);
        assert_eq!(FISH[0].name, "Spindlefin");
        assert_eq!(FISH[0].id, "Spindle");
        assert_eq!(FISH[FISH_COUNT - 1].name, "Greenleaf");
    }

    #[test]
    fn every_group_has_fish_and_every_fish_a_scene() {
        for (g, group) in GROUPS.iter().enumerate() {
            assert!(fish_in_group(g).next().is_some(), "group {} is empty", group.id);
        }
        for (i, f) in FISH.iter().enumerate() {
            assert!(GROUPS.iter().any(|g| g.fish.contains(&i)), "{} is in no group", f.id);
        }
        for f in &FISH {
            assert!(!f.scenes.is_empty(), "{} has no scenes", f.id);
            assert!(f.best_chance > 0.0 && f.best_chance <= 1.0, "{} chance", f.id);
            for s in f.best_scenes {
                assert!(f.in_scene(s), "{}: best scene {s} is not in its scenes", f.id);
            }
        }
    }

    #[test]
    fn lookup_by_code_name() {
        assert_eq!(index_of("Spindle"), Some(0));
        assert_eq!(FISH[index_of("Deep Fly").unwrap()].name, "Lady's Veil");
        assert_eq!(index_of("Spindlefin"), None);
    }

    #[test]
    fn lookup_by_item() {
        assert_eq!(index_of_item("Reelbug Spindle"), Some(0));
        // Not "Reelbug " + the code name.
        assert_eq!(index_of_item("Reelbug Gold Spindle"), index_of("Spindle Gold"));
        assert_eq!(index_of_item("Spindle"), None);
    }
}
