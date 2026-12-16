//! Which groups are on screen. Pure logic, no UI: the hotkeys and the settings window both go
//! through [`ViewConfig::apply`].

use std::collections::BTreeSet;

use fish_data::{GROUP_COUNT, GROUPS};
use serde::{Deserialize, Serialize};

use crate::color::Rgb;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Every fish in the journal.
    #[default]
    All,
    /// The groups ticked in settings.
    Selected,
    /// One group at a time, stepped through with the next/previous hotkeys.
    Single,
    /// The groups with a pool in the room Hornet is standing in.
    Room,
}

/// Everything a hotkey can do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// Flip between all fish and the grouped view that was showing before.
    ToggleAll,
    NextGroup,
    PrevGroup,
    /// Tick or untick one group (index into `GROUPS`) in the selected view.
    ToggleGroup(usize),
    ToggleHideCaught,
    /// Forget the marks made by clicking tiles.
    ClearMarks,
    /// Put the cast counter back to zero.
    ResetCasts,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ViewConfig {
    pub mode: Mode,
    /// Group ids shown in [`Mode::Selected`].
    pub selected: BTreeSet<String>,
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
    /// AVAILABLE / CAUGHT / TOTAL.
    pub show_counter: bool,
    /// CASTS: how many times the line has been thrown since the count was last reset.
    pub show_casts: bool,
    pub always_on_top: bool,
    /// Side of a fish's square cell, in points.
    pub cell_size: f32,
    /// Cells per row; 0 fits as many as the window is wide.
    pub columns: usize,
    /// Space between cells.
    pub gap: f32,
    pub colors: Colors,
    pub text: Text,
    /// The grouped mode [`Action::ToggleAll`] goes back to.
    #[serde(skip)]
    back: Mode,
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
    /// Size of a fish's name in its cell; 0 scales it with the cell.
    pub name_size: f32,
    pub counter_size: f32,
    pub heading_size: f32,
}

impl Default for Text {
    fn default() -> Self {
        Self { font: String::new(), name_size: 0.0, counter_size: 14.0, heading_size: 14.0 }
    }
}

impl Default for ViewConfig {
    fn default() -> Self {
        Self {
            mode: Mode::All,
            selected: GROUPS.iter().map(|g| g.id.to_owned()).collect(),
            focus: GROUPS[0].id.to_owned(),
            hide_caught: false,
            show_headers: false,
            show_status: true,
            show_room: true,
            show_counter: true,
            show_casts: false,
            always_on_top: false,
            cell_size: 56.0,
            columns: 0,
            gap: 0.0,
            colors: Colors::default(),
            text: Text::default(),
            back: Mode::Selected,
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

    pub fn set_mode(&mut self, mode: Mode) {
        if mode != Mode::All {
            self.back = mode;
        }
        self.mode = mode;
    }

    /// Indices into `GROUPS` of the groups to draw, in table order. `scene` is the room
    /// Hornet is in, which only [`Mode::Room`] looks at.
    pub fn visible_groups(&self, scene: &str) -> Vec<usize> {
        let all = 0..GROUP_COUNT;
        match self.mode {
            Mode::All => all.collect(),
            Mode::Selected => all.filter(|&g| self.is_selected(g)).collect(),
            Mode::Single => vec![self.focus_index()],
            Mode::Room => all.filter(|&g| GROUPS[g].in_scene(scene)).collect(),
        }
    }

    /// Indices into `FISH` of the fish in the visible groups, each once, in journal order.
    pub fn visible_fish(&self, scene: &str) -> Vec<usize> {
        let fish: BTreeSet<usize> =
            self.visible_groups(scene).into_iter().flat_map(|g| GROUPS[g].fish).copied().collect();
        fish.into_iter().collect()
    }

    /// [`Action::ClearMarks`] and [`Action::ResetCasts`] are not view changes and are left to
    /// the caller.
    pub fn apply(&mut self, action: Action) {
        match action {
            Action::ToggleAll => {
                let next = if self.mode == Mode::All { self.back } else { Mode::All };
                self.set_mode(next);
            }
            Action::NextGroup => self.step(1),
            Action::PrevGroup => self.step(GROUP_COUNT - 1),
            Action::ToggleGroup(group) => {
                let id = GROUPS[group].id;
                if !self.selected.remove(id) {
                    self.selected.insert(id.to_owned());
                }
                self.set_mode(Mode::Selected);
            }
            Action::ToggleHideCaught => self.hide_caught = !self.hide_caught,
            Action::ClearMarks | Action::ResetCasts => {}
        }
    }

    /// Entering the single view shows the focused group; a further press moves on.
    fn step(&mut self, by: usize) {
        if self.mode == Mode::Single {
            self.focus = GROUPS[(self.focus_index() + by) % GROUP_COUNT].id.to_owned();
        }
        self.set_mode(Mode::Single);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_shows_every_group() {
        let view = ViewConfig::default();
        assert_eq!(view.visible_groups("").len(), GROUP_COUNT);
    }

    #[test]
    fn toggling_a_group_switches_to_the_selected_view() {
        let mut view = ViewConfig::default();
        view.apply(Action::ToggleGroup(3));
        assert_eq!(view.mode, Mode::Selected);
        assert!(!view.visible_groups("").contains(&3));
        assert_eq!(view.visible_groups("").len(), GROUP_COUNT - 1);
        view.apply(Action::ToggleGroup(3));
        assert!(view.visible_groups("").contains(&3));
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
    fn room_shows_the_groups_with_a_pool_there() {
        let view = ViewConfig { mode: Mode::Room, ..Default::default() };
        assert!(view.visible_groups("").is_empty());
        let groups = view.visible_groups("Greymoor_15");
        assert!(!groups.is_empty());
        assert!(groups.iter().all(|&g| GROUPS[g].in_scene("Greymoor_15")));
        let fish = view.visible_fish("Greymoor_15");
        assert!(fish.is_sorted());
        assert!(fish.iter().all(|&i| fish_data::FISH[i].in_scene("Greymoor_15")));
    }

    #[test]
    fn all_groups_together_are_all_fish_once() {
        let fish = ViewConfig::default().visible_fish("");
        assert_eq!(fish, (0..fish_data::FISH_COUNT).collect::<Vec<_>>());
    }

    #[test]
    fn toggle_all_returns_to_the_grouped_view_it_left() {
        let mut view = ViewConfig::default();
        view.apply(Action::NextGroup);
        view.apply(Action::ToggleAll);
        assert_eq!(view.mode, Mode::All);
        view.apply(Action::ToggleAll);
        assert_eq!(view.mode, Mode::Single);
    }

    #[test]
    fn an_unknown_focus_falls_back_to_the_first_group() {
        let view = ViewConfig { mode: Mode::Single, focus: "gone".into(), ..Default::default() };
        assert_eq!(view.visible_groups(""), [0]);
    }
}
