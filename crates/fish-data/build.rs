//! Turns `data/fish.toml` into a `static` table, so the wasm reader and the app are compiled
//! from the same list in the same order and neither parses anything at run time.

use std::{collections::HashSet, env, fmt::Write, fs, path::PathBuf};

use serde::Deserialize;

#[derive(Deserialize)]
struct Data {
    group: Vec<Group>,
    fish: Vec<Fish>,
}

#[derive(Deserialize)]
struct Group {
    id: String,
    name: String,
    scenes: Vec<String>,
    fish: Vec<String>,
}

#[derive(Deserialize)]
struct Fish {
    id: String,
    item: String,
    reel: String,
    name: String,
    hint: String,
    rod: String,
    best_pool: String,
    best_chance: f32,
    best_scenes: Vec<String>,
    scenes: Vec<String>,
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let path = manifest.join("../../data/fish.toml");
    println!("cargo::rerun-if-changed={}", path.display());

    let text = fs::read_to_string(&path).expect("data/fish.toml is readable");
    let data: Data = toml::from_str(&text).expect("data/fish.toml parses");

    let mut seen = HashSet::new();
    for g in &data.group {
        assert!(seen.insert(&g.id), "duplicate group id {:?}", g.id);
    }
    let mut seen = HashSet::new();
    for f in &data.fish {
        assert!(seen.insert(&f.id), "duplicate fish id {:?}", f.id);
        // The protocol separates counts with commas and the config keys marks by id.
        assert!(!f.id.contains([',', '=', '\n']), "fish id {:?} has a reserved character", f.id);
        // An empty item would never match and the fish could never show as caught.
        assert!(!f.item.is_empty(), "fish {:?} has no item: run tools/import_game.py", f.id);
        assert!(!f.reel.is_empty(), "fish {:?} has no reel: run tools/import_game.py", f.id);
    }
    // Two fish with one would be counted as each other.
    let mut seen = HashSet::new();
    for f in &data.fish {
        assert!(seen.insert(&f.reel), "two fish share the reel animation {:?}", f.reel);
    }

    let mut out = String::new();
    writeln!(out, "pub const GROUP_COUNT: usize = {};", data.group.len()).unwrap();
    writeln!(out, "pub const FISH_COUNT: usize = {};", data.fish.len()).unwrap();
    writeln!(out, "pub const TABLE_HASH: u32 = {:#010x};", table_hash(&data.fish)).unwrap();

    writeln!(out, "pub static GROUPS: [Group; GROUP_COUNT] = [").unwrap();
    for g in &data.group {
        let fish: Vec<usize> = g
            .fish
            .iter()
            .map(|id| {
                data.fish
                    .iter()
                    .position(|f| &f.id == id)
                    .unwrap_or_else(|| panic!("group {:?} names unknown fish {id:?}", g.id))
            })
            .collect();
        assert!(fish.is_sorted(), "group {:?}: fish are not in journal order", g.id);
        // A pool is lava or water, and no fish lives in both but the "somewhat-lava" ones.
        let rods = |wanted: &[&str]| fish.iter().any(|&i| wanted.contains(&&*data.fish[i].rod));
        let lava = rods(&["lava"]);
        assert!(!(lava && rods(&["", "lifeblood"])), "group {:?} is both lava and water", g.id);
        writeln!(
            out,
            "    Group {{ id: {:?}, name: {:?}, scenes: &{:?}, fish: &{:?}, lava: {lava} }},",
            g.id, g.name, g.scenes, fish
        )
        .unwrap();
    }
    writeln!(out, "];").unwrap();

    writeln!(out, "pub static FISH: [Fish; FISH_COUNT] = [").unwrap();
    for f in &data.fish {
        let rod = match f.rod.as_str() {
            "" => "Rod::Any",
            "lifeblood" => "Rod::Lifeblood",
            "lava" => "Rod::Lava",
            "somewhat-lava" => "Rod::SomewhatLava",
            other => panic!("fish {:?} has unknown rod {other:?}", f.id),
        };
        writeln!(
            out,
            "    Fish {{ id: {:?}, item: {:?}, reel: {:?}, name: {:?}, hint: {:?}, rod: {rod}, \
             best_pool: {:?}, best_chance: {:?}, best_scenes: &{:?}, scenes: &{:?} }},",
            f.id,
            f.item,
            f.reel,
            f.name,
            f.hint,
            f.best_pool,
            f.best_chance,
            f.best_scenes,
            f.scenes
        )
        .unwrap();
    }
    writeln!(out, "];").unwrap();

    let dest = PathBuf::from(env::var("OUT_DIR").unwrap()).join("table.rs");
    fs::write(dest, out).unwrap();
}

/// FNV-1a over the ids in order: two builds agree on it exactly when they agree on which fish
/// sits at which index, which is all the protocol's positional list depends on.
fn table_hash(fish: &[Fish]) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for f in fish {
        for b in f.id.bytes().chain(*b"\n") {
            hash ^= b as u32;
            hash = hash.wrapping_mul(0x0100_0193);
        }
    }
    hash
}
