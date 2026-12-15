//! Fish pictures: the PNGs in `assets/icons`, built into the executable, each replaceable by a
//! file the runner drops in an `icons` folder. A fish with neither shows its name.
//!
//! A fish's picture is `<code name>.png` or `<journal name>.png` ("Spindle.png" or
//! "Spindlefin.png"). The folders are `icons/` beside the settings file, then beside the exe.

use std::{fs, path::PathBuf};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use fish_data::{FISH, FISH_COUNT, Fish};

use crate::config;

// `EMBEDDED`, written by build.rs.
include!(concat!(env!("OUT_DIR"), "/icons.rs"));

pub struct Icons {
    textures: [Option<TextureHandle>; FISH_COUNT],
    pub loaded: usize,
}

/// The folders searched for replacements, in order.
pub fn dirs() -> Vec<PathBuf> {
    let beside_config = config::path().and_then(|p| Some(p.parent()?.join("icons")));
    let beside_exe = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("icons")));
    beside_config.into_iter().chain(beside_exe).collect()
}

/// The PNG for a fish and where it came from: the runner's file if there is one, else the
/// built-in picture.
fn find(fish: &Fish, dirs: &[PathBuf]) -> Option<(String, Vec<u8>)> {
    let names = [fish.id, fish.name];
    let file =
        dirs.iter().flat_map(|d| names.map(|n| d.join(format!("{n}.png")))).find(|p| p.is_file());
    if let Some(path) = file {
        // An unreadable replacement falls through to the built-in picture.
        if let Ok(bytes) = fs::read(&path) {
            return Some((path.display().to_string(), bytes));
        }
    }
    let (stem, bytes) = EMBEDDED.iter().find(|(stem, _)| names.contains(stem))?;
    Some((format!("built-in {stem}.png"), bytes.to_vec()))
}

impl Icons {
    /// Loads what is there. A picture that does not decode goes to `log`; the fish then shows
    /// its name.
    pub fn load(ctx: &egui::Context, mut log: impl FnMut(String)) -> Self {
        let dirs = dirs();
        let mut loaded = 0;
        let textures = std::array::from_fn(|i| {
            let (origin, bytes) = find(&FISH[i], &dirs)?;
            match image::load_from_memory(&bytes) {
                Ok(img) => {
                    let img = img.to_rgba8();
                    let size = [img.width() as usize, img.height() as usize];
                    let pixels = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
                    loaded += 1;
                    // The game's art is drawn larger than a cell; smooth it on the way down.
                    Some(ctx.load_texture(FISH[i].id, pixels, TextureOptions::LINEAR))
                }
                Err(e) => {
                    log(format!("{origin}: {e}"));
                    None
                }
            }
        });
        Self { textures, loaded }
    }

    pub fn get(&self, fish: usize) -> Option<&TextureHandle> {
        self.textures[fish].as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PNG in assets/icons that matches no fish is a typo in its name.
    #[test]
    fn every_built_in_picture_belongs_to_a_fish() {
        for (stem, _) in EMBEDDED {
            assert!(
                FISH.iter().any(|f| f.id == *stem || f.name == *stem),
                "assets/icons/{stem}.png matches no fish id or name"
            );
        }
    }
}
