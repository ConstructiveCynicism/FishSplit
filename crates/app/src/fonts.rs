//! The typeface of the tally's own text (fish names, counter, headings): the built-in one, or
//! any font installed on the system.
//!
//! The chosen font is registered as its own family, [`family`], with the built-in fonts behind
//! it for characters it lacks. The Settings window keeps the built-in font, so picking a
//! symbol or display font can never make the settings unreadable.

use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use fontdb::{Database, Family, Query};

const FAMILY: &str = "tally";
const CHOSEN: &str = "tally-chosen";

/// The family tally text is drawn in.
pub fn family() -> FontFamily {
    FontFamily::Name(FAMILY.into())
}

/// The fonts installed on this machine. Scanning them takes a moment, so it is done the first
/// time something needs it rather than at every start.
pub struct System {
    db: Database,
    /// Family names, sorted, each once.
    pub families: Vec<String>,
}

impl System {
    pub fn load() -> Self {
        let mut db = Database::new();
        db.load_system_fonts();
        let mut families: Vec<String> =
            db.faces().filter_map(|f| Some(f.families.first()?.0.clone())).collect();
        families.sort_by_key(|f| f.to_lowercase());
        families.dedup();
        Self { db, families }
    }

    /// The regular face of a family: its file's bytes and the face's index in that file.
    fn face(&self, name: &str) -> Option<(Vec<u8>, u32)> {
        let query = Query { families: &[Family::Name(name)], ..Query::default() };
        let id = self.db.query(&query)?;
        self.db.with_face_data(id, |data, index| (data.to_vec(), index))
    }
}

/// Makes `name` the tally's font; `""` is the built-in font. `system` is scanned if it has not
/// been and a font is asked for. On an error the built-in font is in effect.
pub fn apply(ctx: &egui::Context, name: &str, system: &mut Option<System>) -> Result<(), String> {
    let mut fonts = FontDefinitions::default();
    let mut chain = fonts.families[&FontFamily::Proportional].clone();
    let mut result = Ok(());
    if !name.is_empty() {
        match system.get_or_insert_with(System::load).face(name) {
            Some((bytes, index)) => {
                let mut data = FontData::from_owned(bytes);
                data.index = index;
                fonts.font_data.insert(CHOSEN.into(), Arc::new(data));
                chain.insert(0, CHOSEN.into());
            }
            None => result = Err(format!("the font {name:?} is not installed; using the built-in")),
        }
    }
    fonts.families.insert(family(), chain);
    ctx.set_fonts(fonts);
    result
}
