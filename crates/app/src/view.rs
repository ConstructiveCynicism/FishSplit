//! Which groups are on screen. Pure logic, no UI: the hotkeys and the settings window both go
//! through [`ViewConfig::apply`].

use std::collections::BTreeSet;

use eframe::egui::Color32;
use fish_data::{FISH_COUNT, GROUP_COUNT, GROUPS};
use serde::{Deserialize, Serialize};

use crate::{MEMORY, color::Rgb, theme};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Every ticked group. The aliases are modes older settings files may name.
    #[default]
    #[serde(alias = "selected", alias = "room")]
    All,
    /// One group at a time, stepped through with the next/previous hotkeys.
    Single,
}

/// Everything a hotkey can do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    NextGroup,
    PrevGroup,
    /// Forget the marks made by clicking tiles.
    ClearMarks,
    /// Count a cast by hand.
    AddCast,
    /// Put the cast counter back to zero.
    ResetCasts,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ViewConfig {
    pub mode: Mode,
    /// Group ids ticked in settings: what [`Mode::All`] shows.
    pub selected: BTreeSet<String>,
    /// In [`Mode::All`], leave out the groups with no pool in the room Hornet is in.
    pub only_room: bool,
    /// Group id shown in [`Mode::Single`].
    pub focus: String,
    /// Drop a fish from the window once it is caught, leaving only what is still needed.
    pub hide_caught: bool,
    /// A heading per group, each group starting its own row. Off gives one unbroken grid.
    pub show_headers: bool,
    /// The strip along the top: the connection dot, the room and the counts.
    pub show_status: bool,
    /// The name of the room Hornet is in, beside the dot.
    pub show_room: bool,
    /// AVAILABLE: fish this room can give that are still needed.
    pub show_available: bool,
    /// CAUGHT: fish this room can give that are already caught.
    pub show_caught: bool,
    /// TOTAL: everything caught, out of [`total_goal`](Self::total_goal).
    pub show_total: bool,
    /// The number TOTAL counts up to.
    pub total_goal: usize,
    /// CASTS: how many times the line has been thrown since the count was last reset.
    pub show_casts: bool,
    /// The "x2" on a fish caught more than once.
    pub show_dupes: bool,
    pub always_on_top: bool,
    /// Side of a fish's square cell, in points.
    pub cell_size: f32,
    /// Cells per row; 0 fits as many as the window is wide.
    pub columns: usize,
    /// Space between cells.
    pub gap: f32,
    pub colors: Colors,
    /// How much of what is behind the window shows through its background and the cells of fish
    /// not caught yet, in percent. Caught and catchable-here cells stay solid, as their colour
    /// is the tally.
    pub transparency: u8,
    /// The cells of fish not caught yet take the colour of the area the fish is in.
    pub area_theme: bool,
    pub text: Text,
}

/// A cell's background says its state; the picture on it stays the same.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Colors {
    /// The window behind the cells (a flat colour, so a capture can key it out).
    pub background: Rgb,
    /// Not caught yet.
    pub needed: Rgb,
    pub caught: Rgb,
    /// Not caught yet, and catchable in the room Hornet is standing in.
    pub here: Rgb,
    /// The counts in the top strip: this room's still-needed and caught fish, and everything
    /// caught so far.
    pub available_text: Rgb,
    pub caught_text: Rgb,
    pub total_text: Rgb,
    pub casts_text: Rgb,
    pub heading_text: Rgb,
    /// Around the text and the dot that are drawn straight on the background.
    pub outline: Rgb,
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            background: Rgb([0x10, 0x12, 0x16]),
            needed: Rgb([0x00, 0x00, 0x00]),
            caught: Rgb([0xf2, 0xb5, 0x30]),
            here: Rgb([0x2f, 0x8f, 0xd8]),
            available_text: Rgb([0x6c, 0xb8, 0xf0]),
            caught_text: Rgb([0xf2, 0xb5, 0x30]),
            total_text: Rgb([0xd6, 0xda, 0xe2]),
            casts_text: Rgb([0x9a, 0xd9, 0x8c]),
            heading_text: Rgb([0xd6, 0xda, 0xe2]),
            outline: Rgb([0x00, 0x00, 0x00]),
        }
    }
}

/// The tally's own text. Fish names are coloured automatically, black or white, to read on
/// their cell.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Text {
    /// Family name of an installed font; empty for the built-in one.
    pub font: String,
    /// The top strip: the room name and the counts.
    pub counter_size: f32,
    pub heading_size: f32,
    /// The "x2" on a fish caught more than once.
    pub dupes_size: f32,
    /// Thickness of the outline around text; 0 for none. It keeps the soft edges of the letters
    /// from blending into a background that a capture keys out.
    pub outline: f32,
}

impl Default for Text {
    fn default() -> Self {
        Self {
            font: String::new(),
            counter_size: 14.0,
            heading_size: 14.0,
            dupes_size: 10.0,
            outline: 1.5,
        }
    }
}

impl Default for ViewConfig {
    fn default() -> Self {
        Self {
            mode: Mode::All,
            selected: GROUPS.iter().map(|g| g.id.to_owned()).collect(),
            focus: GROUPS[0].id.to_owned(),
            only_room: false,
            hide_caught: false,
            show_headers: false,
            show_status: true,
            show_room: true,
            show_available: true,
            show_caught: true,
            show_total: true,
            total_goal: FISH_COUNT,
            show_casts: false,
            show_dupes: true,
            always_on_top: false,
            cell_size: 56.0,
            columns: 0,
            gap: 0.0,
            colors: Colors::default(),
            transparency: 0,
            area_theme: false,
            text: Text::default(),
        }
    }
}

impl ViewConfig {
    pub fn focus_index(&self) -> usize {
        GROUPS.iter().position(|g| g.id == self.focus).unwrap_or(0)
    }

    pub fn is_selected(&self, group: usize) -> bool {
        self.selected.contains(GROUPS[group].id)
    }

    /// The colour of the cell of a fish not caught yet, shown for being in one of `groups`.
    pub fn needed_cell(&self, fish: usize, groups: &[usize]) -> Rgb {
        let area = self.area_theme.then(|| theme::fish_area(fish, groups)).flatten();
        area.map_or(self.colors.needed, |area| area.color)
    }

    /// A background colour, let through as far as `transparency` says.
    pub fn see_through(&self, color: Rgb) -> Color32 {
        let solid = 100 - u32::from(self.transparency.min(100));
        let [r, g, b] = color.0;
        Color32::from_rgba_unmultiplied(r, g, b, ((solid * 255 + 50) / 100) as u8)
    }

    /// Ticks or unticks every group.
    pub fn select_all(&mut self, ticked: bool) {
        self.selected.clear();
        if ticked {
            self.selected.extend(GROUPS.iter().map(|g| g.id.to_owned()));
        }
    }

    /// Whether the view follows Hornet from room to room.
    pub fn follows_room(&self) -> bool {
        // Without the game there is no telling which room that is.
        MEMORY && self.only_room && self.mode == Mode::All
    }

    /// Indices into `GROUPS` of the groups to draw, in table order. `scene` is the room Hornet
    /// is in.
    pub fn visible_groups(&self, scene: &str) -> Vec<usize> {
        match self.mode {
            Mode::All => (0..GROUP_COUNT)
                .filter(|&g| self.is_selected(g))
                .filter(|&g| !self.follows_room() || GROUPS[g].in_scene(scene))
                .collect(),
            Mode::Single => vec![self.focus_index()],
        }
    }

    /// Indices into `FISH` of the fish in the visible groups, each once, in journal order.
    pub fn visible_fish(&self, scene: &str) -> Vec<usize> {
        let fish: BTreeSet<usize> =
            self.visible_groups(scene).into_iter().flat_map(|g| GROUPS[g].fish).copied().collect();
        fish.into_iter().collect()
    }

    /// The marks and the cast counter are not part of the view and are left to the caller.
    pub fn apply(&mut self, action: Action) {
        match action {
            Action::NextGroup => self.step(1),
            Action::PrevGroup => self.step(GROUP_COUNT - 1),
            Action::ClearMarks | Action::AddCast | Action::ResetCasts => {}
        }
    }

    /// Entering the single view shows the focused group; a further press moves on.
    fn step(&mut self, by: usize) {
        if self.mode == Mode::Single {
            self.focus = GROUPS[(self.focus_index() + by) % GROUP_COUNT].id.to_owned();
        }
        self.mode = Mode::Single;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_shows_the_ticked_groups() {
        let mut view = ViewConfig::default();
        assert_eq!(view.visible_groups("").len(), GROUP_COUNT);
        view.selected.remove(GROUPS[3].id);
        assert!(!view.visible_groups("").contains(&3));
        assert_eq!(view.visible_groups("").len(), GROUP_COUNT - 1);
    }

    #[test]
    fn every_group_can_be_ticked_or_unticked_at_once() {
        let mut view = ViewConfig::default();
        view.select_all(false);
        assert!(view.visible_fish("").is_empty());
        view.select_all(true);
        assert_eq!(view.visible_groups("").len(), GROUP_COUNT);
    }

    #[test]
    fn stepping_enters_single_then_wraps() {
        let mut view = ViewConfig::default();
        view.apply(Action::NextGroup);
        assert_eq!(view.visible_groups(""), [0]);
        view.apply(Action::NextGroup);
        assert_eq!(view.visible_groups(""), [1]);
        view.apply(Action::PrevGroup);
        view.apply(Action::PrevGroup);
        assert_eq!(view.visible_groups(""), [GROUP_COUNT - 1]);
    }

    #[test]
    fn all_groups_together_are_all_fish_once() {
        let fish = ViewConfig::default().visible_fish("");
        assert_eq!(fish, (0..FISH_COUNT).collect::<Vec<_>>());
    }

    #[test]
    fn needed_cells_are_plain_or_themed() {
        let mut view = ViewConfig::default();
        let slab = GROUPS.iter().position(|g| g.id == "slab").unwrap();
        let fish = GROUPS[slab].fish[0];
        assert_eq!(view.needed_cell(fish, &[slab]), view.colors.needed);
        view.area_theme = true;
        assert_ne!(view.needed_cell(fish, &[slab]), view.colors.needed);
    }

    #[test]
    fn transparency_runs_from_solid_to_nothing() {
        let color = Rgb([200, 100, 0]);
        let at =
            |transparency| ViewConfig { transparency, ..Default::default() }.see_through(color);
        assert_eq!(at(0), color.color());
        assert_eq!(at(50).a(), 128);
        assert_eq!(at(100), Color32::TRANSPARENT);
    }

    #[test]
    fn an_unknown_focus_falls_back_to_the_first_group() {
        let view = ViewConfig { mode: Mode::Single, focus: "gone".into(), ..Default::default() };
        assert_eq!(view.visible_groups(""), [0]);
    }

    #[cfg(feature = "memory")]
    #[test]
    fn only_room_shows_the_ticked_groups_with_a_pool_there() {
        let scene = "Greymoor_15";
        let mut view = ViewConfig { only_room: true, ..Default::default() };
        assert!(view.visible_groups("").is_empty());
        let groups = view.visible_groups(scene);
        assert!(!groups.is_empty());
        assert!(groups.iter().all(|&g| GROUPS[g].in_scene(scene)));

        view.selected.remove(GROUPS[groups[0]].id);
        assert_eq!(view.visible_groups(scene), groups[1..]);

        // A single group is shown wherever Hornet is.
        view.mode = Mode::Single;
        assert_eq!(view.visible_groups(""), [0]);
    }
}
