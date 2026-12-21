//! Area themes: the cell of a fish not caught yet takes the colour of the area it is found in.

use fish_data::GROUPS;

use crate::color::Rgb;

/// A part of the map with a colour of its own.
pub struct Area {
    /// What the ids of its groups start with.
    id: &'static str,
    /// Muted, so that the fish and the text stand out from it.
    pub color: Rgb,
}

const fn area(id: &'static str, color: [u8; 3]) -> Area {
    Area { id, color: Rgb(color) }
}

/// The areas and their colours are picked by hand and are deliberately not settings. A group
/// belongs to the first area whose id its own id starts with, so order matters: Blue Island
/// ("bay-blue-island") has to come before the rest of the bay ("bay").
static AREAS: [Area; 14] = [
    area("lava", [0x7a, 0x34, 0x20]),
    area("citadel", [0x85, 0x70, 0x33]),
    area("greymoor", [0x58, 0x5b, 0x61]),
    area("memorium", [0x47, 0x70, 0x36]),
    area("moss", [0x55, 0x5a, 0x2c]),
    area("swamp", [0x36, 0x44, 0x30]),
    area("white-lake", [0xa6, 0xa8, 0xab]),
    area("peak", [0x8d, 0xad, 0xbf]),
    area("shellwood", [0x5c, 0x45, 0x30]),
    area("slab", [0x1c, 0x27, 0x47]),
    area("sprintmaster-cave", [0x1f, 0x3f, 0x80]),
    area("shakra", [0x35, 0x86, 0xa3]),
    area("bay-blue-island", [0x3a, 0x7d, 0x9e]),
    area("bay", [0x1d, 0x50, 0x6b]),
];

fn area_of(group: usize) -> Option<usize> {
    let id = match GROUPS[group].id {
        // Mossy, whatever its name.
        "bonegrave" => "moss",
        id => id,
    };
    AREAS.iter().position(|a| id.starts_with(a.id))
}

/// The area a fish (an index into `FISH`) stands for among the groups on screen (indices into
/// `GROUPS`): the one most of its groups there are in, or between two with as many, the one whose
/// groups can give more fish. `None` if none of the groups has the fish.
pub fn fish_area(fish: usize, groups: &[usize]) -> Option<&'static Area> {
    let mut weight = [(0, 0); AREAS.len()];
    for &group in groups.iter().filter(|&&g| GROUPS[g].fish.contains(&fish)) {
        if let Some(area) = area_of(group) {
            weight[area].0 += 1;
            weight[area].1 += GROUPS[group].fish.len();
        }
    }
    // `max_by_key` takes the last of equals; reversed, that is the first in the table.
    let (area, weight) = weight.into_iter().enumerate().rev().max_by_key(|&(_, weight)| weight)?;
    (weight.0 > 0).then_some(&AREAS[area])
}

#[cfg(test)]
mod tests {
    use fish_data::FISH;

    use super::*;

    fn area(fish: &str, groups: &[&str]) -> Option<&'static str> {
        let fish = FISH.iter().position(|f| f.id == fish).unwrap();
        let groups: Vec<usize> =
            groups.iter().map(|id| GROUPS.iter().position(|g| g.id == *id).unwrap()).collect();
        fish_area(fish, &groups).map(|a| a.id)
    }

    #[test]
    fn every_area_has_groups_and_every_group_an_area() {
        for (i, area) in AREAS.iter().enumerate() {
            assert!((0..GROUPS.len()).any(|g| area_of(g) == Some(i)), "{}", area.id);
        }
        for (i, group) in GROUPS.iter().enumerate() {
            assert!(area_of(i).is_some(), "{}", group.id);
        }
    }

    #[test]
    fn one_group_gives_its_own_area() {
        assert_eq!(area("Urchin", &["bay-clam"]), Some("bay"));
        assert_eq!(area("Blue Tock", &["bay-blue-island-left"]), Some("bay-blue-island"));
        assert_eq!(area("Stick", &["memorium-shellwood"]), Some("memorium"));
        assert_eq!(area("Moss", &["bonegrave"]), Some("moss"));
        assert_eq!(area("Moss", &["bay-clam"]), None);
    }

    #[test]
    fn the_area_with_most_of_the_fishs_groups_wins_then_the_most_fish() {
        let shellwood = ["memorium-shellwood", "shellwood-high", "shellwood-low"];
        assert_eq!(area("Stick", &shellwood), Some("shellwood"));
        // Groups without the fish do not count.
        assert_eq!(area("Stick", &["memorium-shellwood", "slab", "slab"]), Some("memorium"));
        // One group each: two fish against four.
        assert_eq!(area("Scuttler", &["slab", "greymoor-low"]), Some("greymoor"));
    }
}
