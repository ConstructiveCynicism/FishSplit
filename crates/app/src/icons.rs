//! Fish pictures: the PNGs in `assets/icons`, built into the executable.
//!
//! A fish's picture is `<code name>.png` or `<journal name>.png` ("Spindle.png" or
//! "Spindlefin.png").

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use fish_data::{FISH, FISH_COUNT, Fish};
use image::imageops::{self, FilterType};

// `EMBEDDED`, written by build.rs.
include!(concat!(env!("OUT_DIR"), "/icons.rs"));

pub struct Icons {
    textures: [Option<TextureHandle>; FISH_COUNT],
    /// The side, in pixels, of the cell the textures were made for.
    side: u32,
}

impl Default for Icons {
    fn default() -> Self {
        Self { textures: [const { None }; FISH_COUNT], side: 0 }
    }
}

fn find(fish: &Fish) -> Option<&'static (&'static str, &'static [u8])> {
    EMBEDDED.iter().find(|(stem, _)| [fish.id, fish.name].contains(stem))
}

/// A fish's picture, as large as fits a square of `side` pixels without stretching it. Resized
/// here rather than while drawing: the graphics card looks at only a few of the picture's pixels
/// for each one on screen, which leaves jagged edges when it shrinks a picture this much.
fn picture(fish: &Fish, side: u32) -> Option<ColorImage> {
    let (_, bytes) = find(fish)?;
    let mut img = image::load_from_memory(bytes).ok()?.to_rgba8();
    // Weighted by alpha, or the unseen colour of transparent pixels bleeds into the edges.
    for p in img.pixels_mut() {
        let alpha = u16::from(p[3]);
        for c in &mut p.0[..3] {
            *c = (u16::from(*c) * alpha / 255) as u8;
        }
    }
    let scale = side as f32 / img.width().max(img.height()) as f32;
    let fitted = |length: u32| ((length as f32 * scale).round() as u32).max(1);
    let (width, height) = (fitted(img.width()), fitted(img.height()));
    let img = imageops::resize(&img, width, height, FilterType::CatmullRom);
    Some(ColorImage::from_rgba_premultiplied([width as usize, height as usize], img.as_raw()))
}

impl Icons {
    /// Makes the pictures the right size for cells of `cell` points, if they are not already.
    pub fn fit(&mut self, ctx: &egui::Context, cell: f32) {
        let side = (cell * ctx.pixels_per_point()).round() as u32;
        if side != self.side {
            self.side = side;
            self.textures = std::array::from_fn(|i| {
                let picture = picture(&FISH[i], side)?;
                Some(ctx.load_texture(FISH[i].id, picture, TextureOptions::LINEAR))
            });
        }
    }

    /// `None` for a fish without a picture, which then shows its name.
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

    #[test]
    fn every_fish_has_a_picture() {
        for fish in &FISH {
            let picture = picture(fish, 41).unwrap_or_else(|| panic!("no picture: {}", fish.name));
            assert_eq!(picture.resolution().into_iter().max(), Some(41), "{}", fish.name);
        }
    }
}
