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
use fish_data::{FISH, FISH_COUNT, Fish, GROUPS, fish_in_group};
use livesplit_hotkey::Hotkey;

use crate::{
    Source, VERSION,
    color::Rgb,
    config::{self, Config},
    fonts,
    hotkeys::Bindings,
    icons::{self, Icons},
    logfile,
    source::{self, Notify},
    state::{Link, Shared, Tracker},
    view::{Action, Mode},
};

/// Space kept clear between a fish's name and the edge of its cell.
const NAME_MARGIN: f32 = 3.0;
/// Below this a name is unreadable whatever is done; small cells are for pictures.
const MIN_NAME_SIZE: f32 = 4.0;
const CONNECTED: Color32 = Color32::from_rgb(60, 200, 100);
const DISCONNECTED: Color32 = Color32::from_rgb(225, 60, 60);

pub fn run(source: Source, settings_open: bool) -> Result<(), String> {
    let (config, warning) = config::load();
    #[cfg_attr(not(windows), expect(unused_mut))]
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Silksong Fish Tally")
            .with_inner_size([780.0, 600.0])
            .with_min_inner_size([16.0, 16.0]),
        ..Default::default()
    };
    #[cfg(windows)]
    direct3d_only(&mut options);
    eframe::run_native(
        "Silksong Fish Tally",
        options,
        Box::new(move |cc| {
            Ok(Box::new(App::new(&cc.egui_ctx, config, warning, source, settings_open)))
        }),
    )
    .map_err(|e| format!("opening the window: {e}"))
}

/// Left to itself the renderer also asks Vulkan and OpenGL what they offer before it picks, and
/// on Windows that can take many seconds (measured: OpenGL 11 s, Vulkan 5 s, Direct3D 12 under
/// one, on a Radeon RX 9070 XT with the game running). `WGPU_BACKEND` still overrides this.
#[cfg(windows)]
fn direct3d_only(options: &mut eframe::NativeOptions) {
    use eframe::egui_wgpu::{WgpuSetup, wgpu};
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.instance_descriptor.backends = wgpu::Backends::DX12.with_env();
        // The default sets memory aside in large blocks for speed; this draws 60 pictures.
        let describe = setup.device_descriptor.clone();
        setup.device_descriptor = Arc::new(move |adapter| {
            let mut device = describe(adapter);
            device.memory_hints = wgpu::MemoryHints::MemoryUsage;
            device
        });
    }
}

/// What the window draws from, copied out so the lock is not held while painting.
struct Snapshot {
    link: Link,
    scene: String,
    caught: Option<[u32; FISH_COUNT]>,
    casts: u32,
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
    /// The size fish names are drawn at, and the settings it was worked out for.
    name_fit: Option<((f32, f32, String), f32)>,
    /// Keeps the window the size of its contents.
    fit: WindowFit,
    /// Fish marked by clicking. Only used while the reader has no catches to report.
    marks: [bool; FISH_COUNT],
    settings_open: bool,
    /// The text in each hotkey field, which may not be a valid hotkey while it is typed.
    hotkey_text: BTreeMap<String, String>,
}

impl App {
    fn new(
        ctx: &egui::Context,
        config: Config,
        warning: Option<String>,
        source: Source,
        settings_open: bool,
    ) -> Self {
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
            name_fit: None,
            fit: WindowFit::default(),
            marks: [false; FISH_COUNT],
            settings_open,
            hotkey_text: BTreeMap::new(),
        }
    }

    fn snapshot(&self) -> Snapshot {
        let t = self.shared.lock().unwrap();
        Snapshot { link: t.link.clone(), scene: t.scene.clone(), caught: t.caught, casts: t.casts }
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::ClearMarks => self.marks = [false; FISH_COUNT],
            Action::ResetCasts => self.shared.lock().unwrap().casts = 0,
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

    /// The strip along the top: a dot (green = game connected, red = not), the room, and the
    /// counts. No status wording - what is going on is in the log file. Returns whether the dot
    /// was clicked, which opens Settings.
    fn status_bar(&mut self, ui: &mut Ui, snap: &Snapshot) -> bool {
        let (view, colors, text) =
            (&self.config.view, &self.config.view.colors, &self.config.view.text);
        let font = FontId::new(text.counter_size, fonts::family());
        ui.horizontal(|ui| {
            let connected = matches!(snap.link, Link::Attached | Link::Unmapped | Link::Demo);
            let (dot, response) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::click());
            let color = if connected { CONNECTED } else { DISCONNECTED };
            ui.painter().circle_filled(dot.center(), 5.0, color);
            let clicked = response.clicked();
            if view.show_room {
                let room = RichText::new(&snap.scene).font(font.clone());
                ui.label(room.color(colors.total_text.color()));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // AVAILABLE and CAUGHT are about the room Hornet is in: of the fish its pools
                // can give, how many are still needed and how many are already caught.
                // TOTAL is the whole journal.
                let here = |i: &usize| FISH[*i].in_scene(&snap.scene);
                let is_caught = |i: &usize| self.count(snap, *i) > 0;
                let available = (0..FISH_COUNT).filter(here).filter(|i| !is_caught(i)).count();
                let caught = (0..FISH_COUNT).filter(here).filter(is_caught).count();
                let total = (0..FISH_COUNT).filter(is_caught).count();
                // Laid out right to left, so the last count comes first.
                let mut counts = Vec::new();
                if view.show_counter {
                    counts.extend([
                        (format!("TOTAL: {total}/{FISH_COUNT}"), colors.total_text),
                        (format!("CAUGHT: {caught}"), colors.caught_text),
                        (format!("AVAILABLE: {available}"), colors.available_text),
                    ]);
                }
                if view.show_casts {
                    counts.push((format!("CASTS: {}", snap.casts), colors.casts_text));
                }
                for (label, color) in counts {
                    ui.label(RichText::new(label).font(font.clone()).color(color.color()));
                }
            });
            clicked
        })
        .inner
    }

    /// The visible fish: one unbroken grid, or a headed grid per group. Returns the width of
    /// the widest grid drawn (0 when there was nothing to draw).
    fn fish_grid(&mut self, ui: &mut Ui, snap: &Snapshot) -> f32 {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let hide_caught = self.config.view.hide_caught;
        if !self.config.view.show_headers {
            // A fish is in several groups; in one grid it appears once.
            let mut fish = self.config.view.visible_fish(&snap.scene);
            fish.retain(|&i| !(hide_caught && self.count(snap, i) > 0));
            return self.cells(ui, snap, &fish);
        }
        let mut width: f32 = 0.0;
        for group in self.config.view.visible_groups(&snap.scene) {
            let fish: Vec<usize> = fish_in_group(group)
                .map(|(i, _)| i)
                .filter(|&i| !(hide_caught && self.count(snap, i) > 0))
                .collect();
            if fish.is_empty() {
                continue;
            }
            let total = fish_in_group(group).count();
            let caught = fish_in_group(group).filter(|&(i, _)| self.count(snap, i) > 0).count();
            ui.label(
                RichText::new(format!("{}  {caught}/{total}", GROUPS[group].name))
                    .font(FontId::new(self.config.view.text.heading_size, fonts::family()))
                    .color(self.config.view.colors.heading_text.color()),
            );
            width = width.max(self.cells(ui, snap, &fish));
        }
        width
    }

    /// The one size every fish name is drawn at: the configured size, brought down until the
    /// longest word of the longest name fits a cell's width and every name fits its height.
    /// One size for all keeps the grid even, and no name is ever broken inside a word.
    fn name_size(&mut self, ui: &Ui) -> f32 {
        let (view, text) = (&self.config.view, &self.config.view.text);
        let key = (view.cell_size, text.name_size, text.font.clone());
        if let Some((cached, size)) = &self.name_fit
            && *cached == key
        {
            return *size;
        }
        let room = view.cell_size - 2.0 * NAME_MARGIN;
        let start = if text.name_size > 0.0 { text.name_size } else { view.cell_size / 5.0 }
            .clamp(MIN_NAME_SIZE, 40.0);
        let painter = ui.painter();
        let font = |size: f32| FontId::new(size, fonts::family());
        let widest = FISH
            .iter()
            .flat_map(|f| f.name.split_whitespace())
            .map(|w| painter.layout_no_wrap(w.to_owned(), font(start), Color32::WHITE).size().x)
            .fold(0.0, f32::max);
        // Down to a half point, so the fit has a little slack.
        let mut size = (start * (room / widest).min(1.0) * 2.0).floor() / 2.0;
        let too_tall = |size: f32| {
            FISH.iter().any(|f| {
                let name = f.name.to_owned();
                painter.layout(name, font(size), Color32::WHITE, room + 0.5).size().y > room
            })
        };
        while size > MIN_NAME_SIZE && too_tall(size) {
            size -= 0.5;
        }
        let size = size.max(MIN_NAME_SIZE);
        self.name_fit = Some((key, size));
        size
    }

    /// Square cells, left to right and wrapping, for the fish at these table indices.
    /// Returns the grid's width.
    fn cells(&mut self, ui: &mut Ui, snap: &Snapshot, fish: &[usize]) -> f32 {
        if fish.is_empty() {
            return 0.0;
        }
        let name_size = self.name_size(ui);
        let view = &self.config.view;
        let (cell, gap, colors) = (view.cell_size, view.gap, view.colors.clone());
        let pitch = cell + gap;
        let columns = match view.columns {
            // The hair's breadth is for a window already fitted to a whole number of cells.
            0 => (((ui.available_width() + gap + 0.01) / pitch).floor() as usize).max(1),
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
            if response.clicked() && snap.caught.is_none() {
                self.marks[i] = !self.marks[i];
            }
        }
        size.x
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
        ui.add_enabled_ui(view.show_status, |ui| {
            ui.checkbox(&mut view.show_room, "Room name");
            ui.checkbox(&mut view.show_counter, "AVAILABLE / CAUGHT / TOTAL");
            ui.horizontal(|ui| {
                ui.checkbox(&mut view.show_casts, "CASTS (times the line has been thrown)");
                if ui.button("Reset").clicked() {
                    self.shared.lock().unwrap().casts = 0;
                }
            });
        });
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
                ("CASTS text", &mut view.colors.casts_text),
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
                .text("Largest fish name size (0 = auto)"),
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
                ("reset_casts", "Reset the cast counter", &mut keys.reset_casts),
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
        ui.collapsing("About", |ui| {
            ui.label(format!("Silksong Fish Tally {VERSION}"));
            for (what, path) in [("Settings", config::path()), ("Log", logfile::path())] {
                if let Some(path) = path {
                    ui.label(format!("{what}: {}", path.display()));
                }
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

        let fill = self.config.view.colors.background.color();
        let mut strip_height = 0.0;
        if self.config.view.show_status {
            let strip = egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(4, 2));
            let panel = egui::Panel::top("status")
                .frame(strip)
                .resizable(false)
                .show_separator_line(false)
                .show(ui, |ui| self.status_bar(ui, &snap));
            strip_height = panel.response.rect.height();
            self.settings_open |= panel.inner;
        }
        let background = egui::Frame::central_panel(ui.style()).fill(fill).inner_margin(0.0);
        let central = egui::CentralPanel::default().frame(background).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.fish_grid(ui, &snap))
        });
        // Read from the window's input, not a response: the cells take every click over the
        // grid, so a context menu on the panel behind them never opened.
        if ui.input(|i| i.pointer.secondary_clicked()) {
            self.settings_open = true;
        }
        let grid = central.inner;
        self.fit.update(&ctx, Vec2::new(grid.inner, strip_height + grid.content_size.y));

        // Its own window: the tally's is only as big as its cells.
        if self.settings_open {
            let window = egui::ViewportBuilder::default()
                .with_title("Silksong Fish Tally - Settings")
                .with_inner_size([440.0, 680.0]);
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("settings"),
                window,
                |ui, _| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| self.settings(ui));
                    });
                    if ui.ctx().input(|i| i.viewport().close_requested()) {
                        self.settings_open = false;
                    }
                },
            );
        }

        self.commit(&ctx);
    }
}

/// Sizes the window to its contents: exactly the grid's width and the strip plus the rows'
/// height, so no background shows beside or below the cells.
///
/// With "cells per row" on fit-to-window the grid follows the window's width, so this snaps
/// the window to a whole number of cells once a resize has come to rest - never during one,
/// which would fight the drag. A size is asked for once: a window manager that refuses it
/// (a tiling one) is not asked again until something changes.
#[derive(Default)]
struct WindowFit {
    seen: Vec2,
    seen_at: f64,
    asked: Option<Vec2>,
}

impl WindowFit {
    /// How long the window must hold a size before it is adjusted.
    const REST: f64 = 0.2;

    fn update(&mut self, ctx: &egui::Context, content: Vec2) {
        let (now, current, monitor) =
            ctx.input(|i| (i.time, i.content_rect().size(), i.viewport().monitor_size));
        if current != self.seen {
            (self.seen, self.seen_at) = (current, now);
            self.asked = None;
        }
        // Nothing to show (no fish in this view) keeps the width it had.
        let mut wanted = Vec2::new(if content.x > 0.0 { content.x } else { current.x }, content.y);
        if let Some(monitor) = monitor {
            wanted = wanted.min(monitor * 0.9);
        }
        wanted = wanted.max(Vec2::splat(16.0));
        if (wanted - current).abs().max_elem() < 0.5 || self.asked == Some(wanted) {
            return;
        }
        if now - self.seen_at < Self::REST {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(Self::REST));
            return;
        }
        self.asked = Some(wanted);
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(wanted));
    }
}

fn apply_window_level(ctx: &egui::Context, on_top: bool) {
    let level = if on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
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
            let mut job = egui::text::LayoutJob::simple(
                fish.name.to_owned(),
                FontId::new(name_size, fonts::family()),
                fill.text(),
                rect.width() - 2.0 * NAME_MARGIN + 0.5,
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
