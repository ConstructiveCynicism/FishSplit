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
    /// A pool of lava, not of water: the group of the fish only lava gives.
    pub lava: bool,
}

impl Group {
    pub fn in_scene(&self, scene: &str) -> bool {
        self.scenes.contains(&scene)
    }

    /// Whether a fish of this group can come out of it on that lure.
    fn gives(&self, fish: usize, lure: Lure) -> bool {
        match lure {
            Lure::Lava => self.lava,
            _ if self.lava => false,
            lure => FISH[fish].rod != Rod::Lifeblood || lure == Lure::Lifeblood,
        }
    }
}

/// What is on the end of the line: `PlayerData.LinecasterToolState`.
///
/// From Silksong 1.1.33404. A fish that names a lure (`Reelbug.requiredLureType`; only the
/// Lifeblood ones do) is left out of the draw on any other (`ReelbugGroup.GetReelbug`). The
/// lure's own "Control" FSM fails a cast into lava unless it is the lava lure, and fails the
/// lava lure's into water.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lure {
    Basic,
    Lava,
    Lifeblood,
}

impl Lure {
    /// The game takes a state it has no lure for as the basic one.
    pub fn from_state(state: i32) -> Self {
        match state {
            1 => Self::Lava,
            2 => Self::Lifeblood,
            _ => Self::Basic,
        }
    }

    pub fn state(self) -> i32 {
        self as i32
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
    /// The animation the fish plays while it is reeled in (`Reelbug.animationReel`), which a
    /// fish out of the water still carries: how memory tells which fish has landed.
    pub reel: &'static str,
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

/// Whether a room can give a fish on the lure that is on the line; on any lure when that is not
/// known.
pub fn catchable(fish: usize, scene: &str, lure: Option<Lure>) -> bool {
    let Some(lure) = lure else { return FISH[fish].in_scene(scene) };
    let mut pools =
        GROUPS.iter().filter(|g| g.in_scene(scene) && g.fish.contains(&fish)).peekable();
    // `Fish::scenes` and `Group::scenes` come from different sheets and can disagree. A fish
    // listed for this room that no group of the room has leaves no pool to judge the lure by,
    // and then counts as catchable rather than being hidden.
    FISH[fish].in_scene(scene) && (pools.peek().is_none() || pools.any(|g| g.gives(fish, lure)))
}

/// Index into [`FISH`] of the fish with this code name.
pub fn index_of(id: &str) -> Option<usize> {
    FISH.iter().position(|f| f.id == id)
}

/// Index into [`FISH`] of the fish with this inventory item name.
pub fn index_of_item(item: &str) -> Option<usize> {
    FISH.iter().position(|f| f.item == item)
}

/// Index into [`FISH`] of the fish with this reel animation.
pub fn index_of_reel(reel: &str) -> Option<usize> {
    FISH.iter().position(|f| f.reel == reel)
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
            assert!(!f.best_scenes.is_empty(), "{} has no best scene", f.id);
            for s in f.best_scenes {
                assert!(f.in_scene(s), "{}: best scene {s} is not in its scenes", f.id);
            }
        }
    }

    #[test]
    fn a_fish_needs_its_lure_and_lava_its_own() {
        let fish = |id| index_of(id).unwrap();
        // A water pool with a Lifeblood fish and ordinary ones.
        let (scene, blue, plain) = (
            "Bay_Cave_10",
            fish("Deep Worm"),
            GROUPS
                .iter()
                .find(|g| g.id == "bay-kelp-deep")
                .and_then(|g| g.fish.iter().copied().find(|&i| FISH[i].rod == Rod::Any))
                .unwrap(),
        );
        assert!(catchable(blue, scene, None) && catchable(plain, scene, None));
        assert!(!catchable(blue, scene, Some(Lure::Basic)));
        assert!(catchable(blue, scene, Some(Lure::Lifeblood)));
        assert!(catchable(plain, scene, Some(Lure::Basic)));
        assert!(catchable(plain, scene, Some(Lure::Lifeblood)));
        assert!(!catchable(plain, scene, Some(Lure::Lava)));
        // Lava takes the lava lure and nothing else.
        let rock = GROUPS.iter().find(|g| g.id == "lava-cauldron-core").unwrap().fish[0];
        assert!(catchable(rock, "Under_18", Some(Lure::Lava)));
        assert!(!catchable(rock, "Under_18", Some(Lure::Basic)));
        assert!(!catchable(rock, "Under_18", Some(Lure::Lifeblood)));
        // In lava and in a few ponds: each on its own lure.
        let worm = fish("Bone Worm Tiny");
        assert!(catchable(worm, "Tut_02", Some(Lure::Basic)));
        assert!(!catchable(worm, "Tut_02", Some(Lure::Lava)));
        assert!(!catchable(worm, "Nowhere", Some(Lure::Basic)));
        assert_eq!(GROUPS.iter().filter(|g| g.lava).count(), 12);
        assert_eq!(Lure::from_state(Lure::Lifeblood.state()), Lure::Lifeblood);
        assert_eq!(Lure::from_state(7), Lure::Basic);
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

    #[test]
    fn lookup_by_reel() {
        assert_eq!(index_of_reel("Spindle Reel"), Some(0));
        // Not always the code name + " Reel".
        assert_eq!(index_of_reel("Iceflake Grand Struggle"), index_of("Grand Iceflake"));
        // Junk has one too.
        assert_eq!(index_of_reel("Junk Grey 3"), None);
    }
}
