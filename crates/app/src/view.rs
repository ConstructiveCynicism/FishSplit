//! Which groups are on screen. Pure logic, no UI: the hotkeys and the settings window both go
//! through [`ViewConfig::apply`].

use std::collections::BTreeSet;

use eframe::egui::Color32;
use fish_data::{FISH, FISH_COUNT, GROUP_COUNT, GROUPS, Rod};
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

/// When TIME, the time the line has been out, is shown.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "kebab-case")]
pub enum TimeMode {
    /// A count of its own in the strip.
    #[default]
    Always,
    /// In place of all the counts, once TOTAL has reached its goal.
    EndOfRun,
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

/// The thickest outline: the strip's margin, or the window's edge would cut it.
pub const MAX_OUTLINE: f32 = 4.0;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ViewConfig {
    pub mode: Mode,
    /// Group ids ticked in settings: what [`Mode::All`] shows.
    pub selected: BTreeSet<String>,
    /// In [`Mode::All`], leave out the groups with no pool in the room Hornet is in. Without
    /// the fishing rod equipped, that is all of them.
    pub only_room: bool,
    /// Show no fish at all while the fishing rod is not equipped.
    pub hide_without_rod: bool,
    /// Group id shown in [`Mode::Single`], with the others of its room if it was entered.
    pub focus: String,
    /// Shift+click marks a fish as rare; the marked ones get a border and a count of their own.
    pub rare_fish: bool,
    /// Code names of the fish marked as rare.
    pub rare: BTreeSet<String>,
    /// Drop a fish from the window once it is caught, leaving only what is still needed.
    pub hide_caught: bool,
    /// Leave out the fish only the lava lure catches: they are not shown and not counted.
    pub exclude_lava: bool,
    /// The same for the fish only the Lifeblood lure catches.
    pub exclude_lifeblood: bool,
    /// A heading per group, each group starting its own row. Off gives one unbroken grid.
    pub show_headers: bool,
    /// The strip along the top: the connection dot and the counts.
    pub show_status: bool,
    /// AVAILABLE: fish this room can give that are still needed.
    pub show_available: bool,
    /// CAUGHT: fish this room can give that are already caught.
    pub show_caught: bool,
    /// TOTAL: everything caught of the fish in play, out of [`goal`](Self::goal).
    pub show_total: bool,
    /// The number TOTAL counts up to, as asked for: [`goal`](Self::goal) is what it comes to.
    pub total_goal: usize,
    /// CASTS: how many times the line has been thrown since the count was last reset.
    pub show_casts: bool,
    /// TIME: how long the line has been out, shown as `time_mode` says.
    pub show_time: bool,
    pub time_mode: TimeMode,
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
    /// How much of what is behind the window shows through its background, in percent.
    pub transparency: u8,
    /// A cell's state colour is a line around it, in place of a fill.
    pub cell_outlines: bool,
    /// How much shows through the cells of fish not caught yet, in percent. This was
    /// `transparency`'s doing too, until it got a setting of its own. Outlines stay solid.
    pub cell_transparency: u8,
    /// The same for the cells of fish caught, and of those catchable in this room. Solid unless
    /// asked otherwise: their colour is the tally.
    pub caught_transparency: u8,
    pub here_transparency: u8,
    /// The cells of fish not caught yet take the colour of the area the fish is in.
    pub area_theme: bool,
    pub text: Text,
    /// The groups of the room the single view moved to, and the focus it left. Another focus is
    /// one picked by hand since, which is then shown alone.
    #[serde(skip)]
    room: Option<(String, Vec<usize>)>,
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
    pub time_text: Rgb,
    /// The border of a fish marked as rare, and the RARE count.
    pub rare: Rgb,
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
            time_text: Rgb([0x9a, 0xd9, 0x8c]),
            rare: Rgb([0xc7, 0x7d, 0xff]),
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
    /// The counts in the top strip.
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
            hide_without_rod: true,
            rare_fish: false,
            rare: BTreeSet::new(),
            hide_caught: false,
            exclude_lava: false,
            exclude_lifeblood: false,
            show_headers: false,
            show_status: true,
            show_available: true,
            show_caught: true,
            show_total: true,
            total_goal: FISH_COUNT,
            show_casts: false,
            show_time: false,
            time_mode: TimeMode::Always,
            show_dupes: true,
            always_on_top: false,
            cell_size: 56.0,
            columns: 0,
            gap: 0.0,
            colors: Colors::default(),
            transparency: 0,
            cell_outlines: false,
            cell_transparency: 0,
            caught_transparency: 0,
            here_transparency: 0,
            area_theme: false,
            text: Text::default(),
            room: None,
        }
    }
}

impl ViewConfig {
    /// Brings every number into the range its slider in Settings has. A file edited by hand
    /// can say anything: an outline of a million never finishes drawing, and a cell of ten
    /// thousand asks for more picture than there is memory.
    pub fn clamp(&mut self) {
        let default = Self::default();
        let within = |value: &mut f32, least: f32, most: f32, default: f32| {
            *value = if value.is_finite() { value.clamp(least, most) } else { default };
        };
        within(&mut self.cell_size, 24.0, 128.0, default.cell_size);
        within(&mut self.gap, 0.0, 8.0, default.gap);
        within(&mut self.text.counter_size, 6.0, 72.0, default.text.counter_size);
        within(&mut self.text.heading_size, 6.0, 72.0, default.text.heading_size);
        within(&mut self.text.dupes_size, 6.0, 72.0, default.text.dupes_size);
        within(&mut self.text.outline, 0.0, MAX_OUTLINE, default.text.outline);
        self.columns = self.columns.min(FISH_COUNT);
        self.total_goal = self.total_goal.clamp(1, 999);
        self.transparency = self.transparency.min(100);
        self.cell_transparency = self.cell_transparency.min(100);
        self.caught_transparency = self.caught_transparency.min(100);
        self.here_transparency = self.here_transparency.min(100);
    }

    /// The fish in play: those of the ticked groups that are not left out for their lure, in
    /// journal order. Which groups are on screen just now does not come into it.
    pub fn fish_in_play(&self) -> BTreeSet<usize> {
        (0..GROUP_COUNT).filter(|&g| self.is_selected(g)).flat_map(|g| self.group_fish(g)).collect()
    }

    /// What TOTAL counts up to: `total_goal`, but no more than there are fish in play. The
    /// setting itself is left alone, so it comes back when the groups are ticked again.
    pub fn goal(&self) -> usize {
        self.total_goal.min(self.fish_in_play().len()).max(1)
    }

    /// Whether a fish is left out for the lure it needs.
    pub fn excluded(&self, fish: usize) -> bool {
        match FISH[fish].rod {
            Rod::Lava => self.exclude_lava,
            Rod::Lifeblood => self.exclude_lifeblood,
            // A fish that also lives in water does not need the lava lure.
            Rod::Any | Rod::SomewhatLava => false,
        }
    }

    /// Whether a fish is marked as rare, and such marks are in use.
    pub fn is_rare(&self, fish: usize) -> bool {
        self.rare_fish && self.rare.contains(FISH[fish].id)
    }

    pub fn toggle_rare(&mut self, fish: usize) {
        if !self.rare.remove(FISH[fish].id) {
            self.rare.insert(FISH[fish].id.to_owned());
        }
    }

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

    /// The window's background colour, let through as far as `transparency` says.
    pub fn see_through(&self, color: Rgb) -> Color32 {
        faded(color, self.transparency)
    }

    /// The fill of the cell of a fish not caught yet, let through as far as `cell_transparency`
    /// says.
    pub fn needed_fill(&self, color: Rgb) -> Color32 {
        faded(color, self.cell_transparency)
    }

    /// The fill of the cell of a fish caught.
    pub fn caught_fill(&self) -> Color32 {
        faded(self.colors.caught, self.caught_transparency)
    }

    /// The fill of the cell of a fish not caught that this room can give.
    pub fn here_fill(&self) -> Color32 {
        faded(self.colors.here, self.here_transparency)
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
    /// is in, or empty while its pools are not to be shown.
    pub fn visible_groups(&self, scene: &str) -> Vec<usize> {
        match self.mode {
            Mode::All => (0..GROUP_COUNT)
                .filter(|&g| self.is_selected(g))
                .filter(|&g| !self.follows_room() || GROUPS[g].in_scene(scene))
                .collect(),
            Mode::Single => match &self.room {
                Some((focus, groups)) if *focus == self.focus => groups.clone(),
                _ => vec![self.focus_index()],
            },
        }
    }

    /// Indices into `FISH` of the fish in the visible groups, each once, in journal order.
    pub fn visible_fish(&self, scene: &str) -> Vec<usize> {
        let fish: BTreeSet<usize> =
            self.visible_groups(scene).into_iter().flat_map(|g| self.group_fish(g)).collect();
        fish.into_iter().collect()
    }

    /// Indices into `FISH` of the fish of one group that are not left out, in journal order.
    pub fn group_fish(&self, group: usize) -> impl Iterator<Item = usize> + '_ {
        GROUPS[group].fish.iter().copied().filter(|&fish| !self.excluded(fish))
    }

    /// The marks and the cast counter are not part of the view and are left to the caller.
    pub fn apply(&mut self, action: Action) {
        match action {
            Action::NextGroup => self.step(1),
            Action::PrevGroup => self.step(GROUP_COUNT - 1),
            Action::ClearMarks | Action::AddCast | Action::ResetCasts => {}
        }
    }

    /// Hornet has come into another room with the fishing rod equipped: the single view moves on
    /// to that room, and shows every group with a pool there. A room without one changes nothing.
    pub fn enter_room(&mut self, scene: &str) {
        let groups: Vec<usize> = (0..GROUP_COUNT).filter(|&g| GROUPS[g].in_scene(scene)).collect();
        if self.mode != Mode::Single || groups.is_empty() {
            return;
        }
        if !groups.contains(&self.focus_index()) {
            self.focus = GROUPS[groups[0]].id.to_owned();
        }
        self.room = Some((self.focus.clone(), groups));
    }

    /// Entering the single view shows the focused group; a further press moves on.
    fn step(&mut self, by: usize) {
        if self.mode == Mode::Single {
            self.focus = GROUPS[(self.focus_index() + by) % GROUP_COUNT].id.to_owned();
        }
        self.mode = Mode::Single;
    }
}

/// A colour with `transparency` percent of what is behind it showing through.
fn faded(color: Rgb, transparency: u8) -> Color32 {
    let solid = 100 - u32::from(transparency.min(100));
    let [r, g, b] = color.0;
    Color32::from_rgba_unmultiplied(r, g, b, ((solid * 255 + 50) / 100) as u8)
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
    fn cells_have_a_transparency_of_their_own() {
        let color = Rgb([200, 100, 0]);
        let view = ViewConfig { transparency: 100, cell_transparency: 50, ..Default::default() };
        assert_eq!(view.see_through(color), Color32::TRANSPARENT);
        assert_eq!(view.needed_fill(color).a(), 128);
        assert_eq!(ViewConfig::default().needed_fill(color), color.color());
        // Each kind of cell by itself.
        assert_eq!((view.caught_fill().a(), view.here_fill().a()), (255, 255));
        let view = ViewConfig { caught_transparency: 20, here_transparency: 100, ..view };
        assert_eq!((view.caught_fill().a(), view.here_fill().a()), (204, 0));
        assert_eq!(view.needed_fill(color).a(), 128);
    }

    #[test]
    fn fish_can_be_left_out_by_the_lure_they_need() {
        let count = |view: &ViewConfig| view.visible_fish("").len();
        let mut view = ViewConfig::default();
        let of = |rod| FISH.iter().filter(|f| f.rod == rod).count();
        view.exclude_lava = true;
        assert_eq!(count(&view), FISH_COUNT - of(Rod::Lava));
        view.exclude_lifeblood = true;
        assert_eq!(count(&view), FISH_COUNT - of(Rod::Lava) - of(Rod::Lifeblood));
        // The one that lives in lava and in a few ponds stays.
        let both = FISH.iter().position(|f| f.rod == Rod::SomewhatLava).unwrap();
        assert!(!view.excluded(both));
        // A group of nothing but lava fish has none left.
        let lava = GROUPS.iter().position(|g| g.lava).unwrap();
        assert!(view.group_fish(lava).all(|fish| FISH[fish].rod != Rod::Lava));
    }

    #[test]
    fn the_goal_is_no_more_than_the_fish_in_play() {
        let mut view = ViewConfig::default();
        assert_eq!(view.goal(), FISH_COUNT);
        view.total_goal = 36;
        assert_eq!(view.goal(), 36);
        view.total_goal = 999;
        assert_eq!(view.goal(), FISH_COUNT);
        view.exclude_lifeblood = true;
        let blue = FISH.iter().filter(|f| f.rod == Rod::Lifeblood).count();
        assert_eq!(view.goal(), FISH_COUNT - blue);
        // One group, in whichever view.
        view.select_all(false);
        view.selected.insert("slab".into());
        view.mode = Mode::Single;
        let slab = GROUPS.iter().position(|g| g.id == "slab").unwrap();
        assert_eq!(view.goal(), view.group_fish(slab).count());
        // Ticked again, the number asked for is back.
        view.total_goal = 36;
        view.select_all(true);
        assert_eq!(view.goal(), 36);
        view.select_all(false);
        assert_eq!(view.goal(), 1);
    }

    #[test]
    fn single_moves_to_the_group_of_a_room_entered() {
        let slab = GROUPS.iter().find(|g| g.id == "slab").unwrap();
        let mut view = ViewConfig { focus: slab.id.into(), ..Default::default() };
        view.enter_room("Greymoor_15");
        assert_eq!(view.focus, slab.id, "only in the single view");
        view.mode = Mode::Single;
        view.enter_room("Bone_01_no_such_room");
        assert_eq!(view.focus, slab.id);
        view.enter_room("Greymoor_15");
        assert!(GROUPS[view.focus_index()].in_scene("Greymoor_15"));
        assert_eq!(view.visible_groups(""), [view.focus_index()]);
        // Three groups have a pool here, and all of them show, also once the rod is put away.
        view.enter_room("Bay_Island");
        let shown = view.visible_groups("");
        assert_eq!(shown.len(), 3);
        assert!(shown.iter().all(|&g| GROUPS[g].in_scene("Bay_Island")));
        // Until one is picked by hand.
        view.apply(Action::NextGroup);
        assert_eq!(view.visible_groups("Bay_Island"), [view.focus_index()]);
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
