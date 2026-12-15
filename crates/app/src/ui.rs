//! The window.

use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, RichText, Sense, Ui, Vec2,
};
use fish_data::{FISH, FISH_COUNT, Fish, GROUPS, Rod, fish_in_group};
use livesplit_hotkey::Hotkey;

use crate::{
    Source, VERSION,
    color::Rgb,
    config::{self, Config},
    fonts,
    hotkeys::Bindings,
    icons::{self, Icons},
    source::{self, Notify},
    state::{Link, Shared, Tracker},
    view::{Action, Mode},
};

const CONNECTED: Color32 = Color32::from_rgb(60, 200, 100);
const DISCONNECTED: Color32 = Color32::from_rgb(225, 60, 60);

pub fn run(source: Source) -> Result<(), String> {
    let (config, warning) = config::load();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Silksong Fish Tally")
            .with_inner_size([780.0, 600.0])
            .with_min_inner_size([220.0, 120.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Silksong Fish Tally",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(&cc.egui_ctx, config, warning, source)))),
    )
    .map_err(|e| format!("opening the window: {e}"))
}

/// What the window draws from, copied out so the lock is not held while painting.
struct Snapshot {
    link: Link,
    scene: String,
    caught: Option<[u32; FISH_COUNT]>,
}

struct App {
    config: Config,
    /// What is on disk / bound / applied, to notice when `config` has moved on.
    saved: Config,
    shared: Shared,
    notify: Notify,
    actions_tx: Sender<Action>,
    actions_rx: Receiver<Action>,
    bindings: Bindings,
    icons: Icons,
    /// The installed fonts, once something has needed the list.
    system_fonts: Option<fonts::System>,
    font_filter: String,
    /// Why the chosen font is not in use, if it is not.
    font_problem: Option<String>,
    /// Fish marked by clicking. Only used while the reader has no catches to report.
    marks: [bool; FISH_COUNT],
    settings_open: bool,
    /// The text in each hotkey field, which may not be a valid hotkey while it is typed.
    hotkey_text: BTreeMap<String, String>,
}

impl App {
    fn new(ctx: &egui::Context, config: Config, warning: Option<String>, source: Source) -> Self {
        let shared = Tracker::shared();
        if let Some(warning) = warning {
            shared.lock().unwrap().log(warning);
        }
        let notify: Notify = {
            let ctx = ctx.clone();
            Arc::new(move || ctx.request_repaint())
        };
        match source {
            Source::Game(wasm) => source::spawn_reader(wasm, shared.clone(), notify.clone()),
            Source::Demo => source::spawn_demo(shared.clone(), notify.clone()),
        }

        let (actions_tx, actions_rx) = mpsc::channel();
        let mut bindings = Bindings::new();
        bindings.rebind(&config.hotkeys, &actions_tx, &notify);
        apply_window_level(ctx, config.view.always_on_top);

        ctx.set_visuals(egui::Visuals::dark());
        let icons = Icons::load(ctx, |line| shared.lock().unwrap().log(line));
        let mut system_fonts = None;
        let font_problem = fonts::apply(ctx, &config.view.text.font, &mut system_fonts).err();

        Self {
            saved: config.clone(),
            config,
            shared,
            notify,
            actions_tx,
            actions_rx,
            bindings,
            icons,
            system_fonts,
            font_filter: String::new(),
            font_problem,
            marks: [false; FISH_COUNT],
            settings_open: false,
            hotkey_text: BTreeMap::new(),
        }
    }

    fn snapshot(&self) -> Snapshot {
        let t = self.shared.lock().unwrap();
        Snapshot { link: t.link.clone(), scene: t.scene.clone(), caught: t.caught }
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::ClearMarks => self.marks = [false; FISH_COUNT],
            other => self.config.view.apply(other),
        }
    }

    /// Times caught, with a click-mark counting as once while the reader has nothing.
    fn count(&self, snap: &Snapshot, fish: usize) -> u32 {
        match &snap.caught {
            Some(counts) => counts[fish],
            None => self.marks[fish] as u32,
        }
    }

    /// Saves, rebinds and re-applies whatever part of the config changed this frame.
    fn commit(&mut self, ctx: &egui::Context) {
        if self.config == self.saved || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        if self.config.hotkeys != self.saved.hotkeys {
            self.bindings.rebind(&self.config.hotkeys, &self.actions_tx, &self.notify);
        }
        if self.config.view.text.font != self.saved.view.text.font {
            let font = &self.config.view.text.font;
            self.font_problem = fonts::apply(ctx, font, &mut self.system_fonts).err();
        }
        if self.config.view.always_on_top != self.saved.view.always_on_top {
            apply_window_level(ctx, self.config.view.always_on_top);
        }
        if let Err(e) = config::save(&self.config) {
            self.shared.lock().unwrap().log(e);
        }
        self.saved = self.config.clone();
    }

    fn status_bar(&mut self, ui: &mut Ui, snap: &Snapshot) {
        ui.horizontal(|ui| {
            let (connected, text) = status_text(snap);
            let color = if connected { CONNECTED } else { DISCONNECTED };
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 5.0, color);
            ui.label(text);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("Settings").clicked() {
                    self.settings_open = !self.settings_open;
                }
                let caught = (0..FISH_COUNT).filter(|&i| self.count(snap, i) > 0).count();
                // Still needed, and this room's pools can give it.
                let available = (0..FISH_COUNT)
                    .filter(|&i| self.count(snap, i) == 0 && FISH[i].in_scene(&snap.scene))
                    .count();
                // Laid out right to left, so the last count comes first.
                let (colors, text) = (&self.config.view.colors, &self.config.view.text);
                let font = FontId::new(text.counter_size, fonts::family());
                for (label, color) in [
                    (format!("TOTAL: {FISH_COUNT}"), colors.total_text),
                    (format!("CAUGHT: {caught}"), colors.caught_text),
                    (format!("AVAILABLE: {available}"), colors.available_text),
                ] {
                    ui.label(RichText::new(label).font(font.clone()).color(color.color()));
                }
            });
        });
    }

    /// The visible fish: one unbroken grid, or a headed grid per group.
    fn fish_grid(&mut self, ui: &mut Ui, snap: &Snapshot) {
        let hide_caught = self.config.view.hide_caught;
        let shown = |app: &Self, group: usize| -> Vec<usize> {
            fish_in_group(group)
                .map(|(i, _)| i)
                .filter(|&i| !(hide_caught && app.count(snap, i) > 0))
                .collect()
        };
        if !self.config.view.show_headers {
            // A fish is in several groups; in one grid it appears once.
            let mut fish = self.config.view.visible_fish(&snap.scene);
            fish.retain(|&i| !(hide_caught && self.count(snap, i) > 0));
            self.cells(ui, snap, &fish);
            return;
        }
        let groups = self.config.view.visible_groups(&snap.scene);
        for group in groups {
            let fish = shown(self, group);
            if fish.is_empty() {
                continue;
            }
            let total = fish_in_group(group).count();
            let caught = fish_in_group(group).filter(|&(i, _)| self.count(snap, i) > 0).count();
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("{}  {caught}/{total}", GROUPS[group].name))
                    .font(FontId::new(self.config.view.text.heading_size, fonts::family()))
                    .color(self.config.view.colors.heading_text.color()),
            )
            .on_hover_text(GROUPS[group].scenes.join(", "));
            self.cells(ui, snap, &fish);
        }
    }

    /// Square cells, left to right and wrapping, for the fish at these table indices.
    fn cells(&mut self, ui: &mut Ui, snap: &Snapshot, fish: &[usize]) {
        if fish.is_empty() {
            return;
        }
        let view = &self.config.view;
        let (cell, gap, colors) = (view.cell_size, view.gap, view.colors.clone());
        let name_size = view.text.name_size;
        let pitch = cell + gap;
        let columns = match view.columns {
            0 => (((ui.available_width() + gap) / pitch).floor() as usize).max(1),
            n => n,
        };
        let rows = fish.len().div_ceil(columns);
        let size =
            Vec2::new(columns.min(fish.len()) as f32 * pitch - gap, rows as f32 * pitch - gap);
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());

        for (n, &i) in fish.iter().enumerate() {
            let offset = Vec2::new((n % columns) as f32 * pitch, (n / columns) as f32 * pitch);
            let rect = Rect::from_min_size(area.min + offset, Vec2::splat(cell));
            let response = ui.interact(rect, ui.scope_id().with(("fish", i)), Sense::click());
            let count = self.count(snap, i);
            let fill = if count > 0 {
                colors.caught
            } else if FISH[i].in_scene(&snap.scene) {
                colors.here
            } else {
                colors.needed
            };
            if ui.is_rect_visible(rect) {
                paint_cell(ui, rect, &FISH[i], self.icons.get(i), fill, count, name_size);
            }
            if response.on_hover_text(describe(&FISH[i])).clicked() && snap.caught.is_none() {
                self.marks[i] = !self.marks[i];
            }
        }
    }

    fn settings(&mut self, ui: &mut Ui) {
        let view = &mut self.config.view;
        ui.horizontal(|ui| {
            ui.label("Show");
            for (mode, label) in [
                (Mode::All, "All 60"),
                (Mode::Selected, "Ticked groups"),
                (Mode::Single, "One group"),
            ] {
                if ui.selectable_label(view.mode == mode, label).clicked() {
                    view.set_mode(mode);
                }
            }
        });
        ui.checkbox(&mut view.hide_caught, "Hide fish once caught");
        ui.checkbox(&mut view.show_headers, "Group headings (each group on its own rows)");
        ui.checkbox(
            &mut view.show_status,
            "Status bar (right-click the window for settings when hidden)",
        );
        ui.checkbox(&mut view.always_on_top, "Always on top");

        ui.separator();
        ui.label(RichText::new("Grid").strong());
        ui.add(egui::Slider::new(&mut view.cell_size, 24.0..=128.0).text("Cell size"));
        ui.add(
            egui::Slider::new(&mut view.columns, 0..=FISH_COUNT).text("Per row (0 = fit window)"),
        );
        ui.add(egui::Slider::new(&mut view.gap, 0.0..=8.0).text("Gap"));
        egui::Grid::new("colors").num_columns(2).show(ui, |ui| {
            for (label, color) in [
                ("Window background", &mut view.colors.background),
                ("Not caught", &mut view.colors.needed),
                ("Caught", &mut view.colors.caught),
                ("Can be caught in this room", &mut view.colors.here),
                ("AVAILABLE text", &mut view.colors.available_text),
                ("CAUGHT text", &mut view.colors.caught_text),
                ("TOTAL text", &mut view.colors.total_text),
                ("Group heading text", &mut view.colors.heading_text),
            ] {
                ui.label(label);
                ui.color_edit_button_srgb(&mut color.0);
                ui.end_row();
            }
        });

        ui.separator();
        ui.label(RichText::new("Text").strong());
        let text = &mut view.text;
        ui.horizontal(|ui| {
            ui.label("Font");
            let shown = if text.font.is_empty() { "Built-in" } else { text.font.as_str() };
            egui::ComboBox::from_id_salt("font").selected_text(shown).width(220.0).show_ui(
                ui,
                |ui| {
                    // Scanned the first time the list is opened.
                    let system = self.system_fonts.get_or_insert_with(fonts::System::load);
                    ui.add(egui::TextEdit::singleline(&mut self.font_filter).hint_text("Search"));
                    ui.selectable_value(&mut text.font, String::new(), "Built-in");
                    let filter = self.font_filter.to_lowercase();
                    for family in &system.families {
                        if family.to_lowercase().contains(&filter) {
                            ui.selectable_value(&mut text.font, family.clone(), family);
                        }
                    }
                },
            );
        });
        if let Some(problem) = &self.font_problem {
            ui.colored_label(Color32::LIGHT_RED, problem);
        }
        ui.add(
            egui::Slider::new(&mut text.name_size, 0.0..=40.0)
                .text("Fish name size (0 = fit cell)"),
        );
        ui.add(egui::Slider::new(&mut text.counter_size, 8.0..=48.0).text("Counter size"));
        ui.add(egui::Slider::new(&mut text.heading_size, 8.0..=48.0).text("Heading size"));

        ui.label(format!(
            "{} of {FISH_COUNT} fish have a picture. To use your own, put <fish name>.png in:",
            self.icons.loaded
        ));
        for dir in icons::dirs() {
            ui.label(RichText::new(dir.display().to_string()).monospace().small());
        }

        ui.separator();
        ui.label(RichText::new("Global hotkeys").strong());
        ui.label(
            "Typed as key names: F5, Numpad1, KeyG, Ctrl+Shift+KeyG. Empty for none. They fire \
             while the game has focus.",
        );
        let keys = &mut self.config.hotkeys;
        egui::Grid::new("hotkeys").num_columns(2).show(ui, |ui| {
            for (id, label, slot) in [
                ("toggle_all", "All 60 / groups", &mut keys.toggle_all),
                ("next_group", "Next group", &mut keys.next_group),
                ("prev_group", "Previous group", &mut keys.prev_group),
                ("toggle_hide_caught", "Hide caught on/off", &mut keys.toggle_hide_caught),
                ("clear_marks", "Clear click-marks", &mut keys.clear_marks),
            ] {
                ui.label(label);
                hotkey_field(ui, &mut self.hotkey_text, id, slot);
                ui.end_row();
            }
        });
        for problem in &self.bindings.problems {
            ui.colored_label(Color32::LIGHT_RED, problem);
        }

        ui.separator();
        ui.label(RichText::new("Groups").strong());
        ui.label(
            "The game's pool groups: pools that share a table of fish. Hover one for its rooms.",
        );
        ui.label("Ticked groups are the ones the \"Ticked groups\" view shows. A group's hotkey ticks or unticks it.");
        egui::Grid::new("groups").num_columns(2).show(ui, |ui| {
            for (group, info) in GROUPS.iter().enumerate() {
                let id = info.id;
                let mut ticked = self.config.view.is_selected(group);
                if ui
                    .checkbox(&mut ticked, info.name)
                    .on_hover_text(info.scenes.join(", "))
                    .changed()
                {
                    if ticked {
                        self.config.view.selected.insert(id.to_owned());
                    } else {
                        self.config.view.selected.remove(id);
                    }
                }
                let mut slot = self.config.hotkeys.groups.get(id).copied();
                hotkey_field(ui, &mut self.hotkey_text, &format!("group:{id}"), &mut slot);
                match slot {
                    Some(key) => self.config.hotkeys.groups.insert(id.to_owned(), key),
                    None => self.config.hotkeys.groups.remove(id),
                };
                ui.end_row();
            }
        });

        ui.separator();
        ui.collapsing("About and log", |ui| {
            ui.label(format!("Silksong Fish Tally {VERSION}"));
            if let Some(path) = config::path() {
                ui.label(format!("Settings: {}", path.display()));
            }
            for line in &self.shared.lock().unwrap().log {
                ui.label(RichText::new(line).monospace().small());
            }
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        while let Ok(action) = self.actions_rx.try_recv() {
            self.act(action);
        }
        let snap = self.snapshot();
        let ctx = ui.ctx().clone();

        if self.config.view.show_status {
            egui::Panel::top("status").show(ui, |ui| self.status_bar(ui, &snap));
        }
        let background = egui::Frame::central_panel(ui.style())
            .fill(self.config.view.colors.background.color())
            .inner_margin(0.0);
        let central = egui::CentralPanel::default().frame(background).show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| self.fish_grid(ui, &snap));
        });
        central.response.context_menu(|ui| {
            if ui.button("Settings").clicked() {
                self.settings_open = true;
                ui.close();
            }
        });

        let mut open = self.settings_open;
        egui::Window::new("Settings")
            .open(&mut open)
            .vscroll(true)
            .default_width(380.0)
            .show(&ctx, |ui| self.settings(ui));
        self.settings_open = open;

        self.commit(&ctx);
    }
}

fn apply_window_level(ctx: &egui::Context, on_top: bool) {
    let level = if on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
}

/// Whether the game is connected (the dot: green or red, nothing in between) and the words
/// beside it, which carry the detail.
fn status_text(snap: &Snapshot) -> (bool, String) {
    match &snap.link {
        Link::Starting => (false, "Starting…".into()),
        Link::Waiting => (false, "Waiting for Silksong".into()),
        Link::Attaching => (false, "Silksong found, connecting…".into()),
        Link::Attached if snap.caught.is_none() => (true, "Connected - no save loaded".into()),
        Link::Attached => (true, format!("Connected  {}", snap.scene)),
        Link::Unmapped => (
            true,
            format!(
                "Connected  {}  - this build cannot read catches yet; click fish to mark them",
                snap.scene
            ),
        ),
        Link::Demo => (true, format!("Demo  {}", snap.scene)),
        Link::Failed(why) => (false, why.clone()),
    }
}

/// One fish's cell: the state colour, then its picture, or its name when there is no picture.
fn paint_cell(
    ui: &Ui,
    rect: Rect,
    fish: &Fish,
    icon: Option<&egui::TextureHandle>,
    fill: Rgb,
    count: u32,
    name_size: f32,
) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, CornerRadius::ZERO, fill.color());
    match icon {
        Some(icon) => {
            // Fitted inside the square without stretching.
            let scale = (rect.size() / icon.resolution_vec2()).min_elem();
            let fitted = Rect::from_center_size(rect.center(), icon.resolution_vec2() * scale);
            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(icon.id(), fitted, uv, Color32::WHITE);
        }
        None => {
            let auto = (rect.width() / 5.0).clamp(8.0, 14.0);
            let font = FontId::new(if name_size > 0.0 { name_size } else { auto }, fonts::family());
            let mut job = egui::text::LayoutJob::simple(
                fish.name.to_owned(),
                font,
                fill.text(),
                rect.width() - 4.0,
            );
            job.halign = Align::Center;
            let galley = painter.layout_job(job);
            // A centred galley is positioned by its middle, not its left edge.
            let top = rect.center().y - galley.size().y / 2.0;
            painter.galley(egui::pos2(rect.center().x, top), galley, fill.text());
        }
    }
    if count > 1 {
        painter.text(
            rect.right_bottom() - Vec2::splat(2.0),
            Align2::RIGHT_BOTTOM,
            format!("x{count}"),
            FontId::new(10.0, fonts::family()),
            fill.text(),
        );
    }
}

fn describe(fish: &Fish) -> String {
    let rod = match fish.rod {
        Rod::Any => "",
        Rod::Lifeblood => "\nNeeds the Lifeblood lure",
        Rod::Lava => "\nLava pools",
        Rod::SomewhatLava => "\nLava pools, and a few others",
    };
    format!(
        "{} ({})\n{}\nBest: {} - {:.0}% per cast\n{}{rod}",
        fish.name,
        fish.id,
        fish.hint,
        fish.best_pool,
        fish.best_chance * 100.0,
        fish.best_scenes.join(", "),
    )
}

/// A text field for a hotkey. `slot` changes only when the text is empty or a valid hotkey; the
/// field turns red while it is neither.
fn hotkey_field(
    ui: &mut Ui,
    texts: &mut BTreeMap<String, String>,
    id: &str,
    slot: &mut Option<Hotkey>,
) {
    let text = texts
        .entry(id.to_owned())
        .or_insert_with(|| slot.map(|k| k.to_string()).unwrap_or_default());
    let parsed: Result<Option<Hotkey>, ()> =
        if text.trim().is_empty() { Ok(None) } else { text.trim().parse().map(Some) };
    let mut edit = egui::TextEdit::singleline(text).desired_width(150.0).hint_text("none");
    if parsed.is_err() {
        edit = edit.text_color(Color32::LIGHT_RED);
    }
    if ui.add(edit).changed() {
        let text = texts[id].trim();
        if text.is_empty() {
            *slot = None;
        } else if let Ok(key) = text.parse() {
            *slot = Some(key);
        }
    }
}
