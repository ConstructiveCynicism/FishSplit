//! The window.

use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    time::Duration,
};

use eframe::egui::{self, Align, Color32, CornerRadius, FontId, Rect, RichText, Sense, Ui, Vec2};
use fish_data::{FISH, FISH_COUNT, Fish, GROUPS, Lure, catchable};
use livesplit_hotkey::KeyCode;

use crate::{
    BUILD, BUILD_DATE, MEMORY, Source, VERSION,
    color::Rgb,
    config::{self, Config},
    fonts,
    hotkeys::Bindings,
    icons::Icons,
    logfile,
    state::{self, Link, Notify, Shared, Tracker},
    view::{Action, Mode, TimeMode},
};

/// Space kept clear between a fish's name and the edge of its cell.
const NAME_MARGIN: f32 = 3.0;
/// Below this a name is unreadable whatever is done; small cells are for pictures.
const MIN_NAME_SIZE: f32 = 4.0;
/// The top strip: the space around the dot, between the items (a share of the font size), and at
/// either end.
const DOT_MARGIN: f32 = 2.0;
const STRIP_GAP: f32 = 0.6;
const STRIP_MARGIN: i8 = 4;
const MAX_OUTLINE: f32 = crate::view::MAX_OUTLINE;
const _: () = assert!(MAX_OUTLINE <= STRIP_MARGIN as f32);
const CONNECTED: Color32 = Color32::from_rgb(60, 200, 100);
/// In a save, but without the fishing rod equipped.
const NO_ROD: Color32 = Color32::from_rgb(70, 150, 240);
/// The game is up, but no save is being played.
const IN_MENU: Color32 = Color32::from_rgb(240, 200, 50);
#[cfg(not(feature = "memory"))]
/// This build does not look for the game. The dot is still the way into Settings.
const BY_HAND: Color32 = Color32::from_rgb(140, 145, 155);
const DISCONNECTED: Color32 = Color32::from_rgb(225, 60, 60);

fn window_icon() -> Arc<egui::IconData> {
    let png = include_bytes!("../../../assets/app-icon.png");
    Arc::new(eframe::icon_data::from_png_bytes(png).expect("the icon is a PNG"))
}

pub fn run(source: Source, settings_open: bool) -> Result<(), String> {
    let (config, warning) = config::load();
    #[cfg_attr(not(windows), expect(unused_mut))]
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("FishSplit")
            .with_icon(window_icon())
            // Whether a window can be see-through is settled when it is made, so it always can.
            .with_transparent(true)
            .with_inner_size([780.0, 600.0])
            .with_min_inner_size([16.0, 16.0]),
        ..Default::default()
    };
    #[cfg(windows)]
    direct3d_only(&mut options);
    eframe::run_native(
        "FishSplit",
        options,
        Box::new(move |cc| {
            #[cfg(windows)]
            {
                square_corners(cc);
                clear_behind(cc);
            }
            Ok(Box::new(App::new(&cc.egui_ctx, config, warning, source, settings_open)))
        }),
    )
    .map_err(|e| format!("opening the window: {e}"))
}

/// Windows 11 rounds a window's corners, which cuts into the cells there: the grid runs right to
/// the window's edge. Windows 10 has square ones and ignores this.
#[cfg(windows)]
fn square_corners(cc: &eframe::CreationContext) {
    use winit::platform::windows::{CornerPreference, WindowExtWindows};
    if let Some(window) = cc.winit_window() {
        window.set_corner_preference(CornerPreference::DoNotRound);
    }
}

/// Keeps the window see-through where nothing is drawn. Windows has a picture of its own behind
/// the renderer's, which nothing here draws to and which starts out white. On a window made
/// transparent, black there is nothing at all, so that is what Windows is told to clear it to.
#[cfg(windows)]
fn clear_behind(cc: &eframe::CreationContext) {
    use windows_sys::Win32::{
        Graphics::Gdi::{BLACK_BRUSH, GetStockObject, InvalidateRect},
        UI::WindowsAndMessaging::{GCLP_HBRBACKGROUND, SetClassLongPtrW},
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Some(window) = cc.winit_window() else { return };
    let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) else {
        return;
    };
    let hwnd = handle.hwnd.get() as *mut std::ffi::c_void;
    // SAFETY: the window is alive, as `window` holds it, and belongs to this thread. A stock
    // brush is never freed.
    unsafe {
        SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, GetStockObject(BLACK_BRUSH) as isize);
        InvalidateRect(hwnd, std::ptr::null(), 1);
    }
}

/// Left to itself the renderer also asks Vulkan and OpenGL what they offer before it picks, and
/// on Windows that can take many seconds (measured: OpenGL 11 s, Vulkan 5 s, Direct3D 12 under
/// one, on a Radeon RX 9070 XT with the game running). `WGPU_BACKEND` still overrides this.
#[cfg(windows)]
fn direct3d_only(options: &mut eframe::NativeOptions) {
    use eframe::egui_wgpu::{WgpuSetup, wgpu};
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        // The default way of putting a picture on the window cannot be see-through.
        setup.instance_descriptor.backend_options.dx12.presentation_system =
            wgpu::Dx12SwapchainKind::DxgiFromVisual;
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
    /// Whose pools to show (`Tracker::fishing_in`).
    scene: String,
    rod: Option<bool>,
    /// `Tracker::rod_off`.
    rod_off: bool,
    lure: Option<Lure>,
    caught: Option<[u32; FISH_COUNT]>,
    marks: [u32; FISH_COUNT],
    /// `Tracker::left`.
    left: [u32; FISH_COUNT],
    casts: u32,
    /// The line: whether its time is running, and how long it has been out in all.
    line_is_out: bool,
    line_out: Duration,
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
    window_icon: Arc<egui::IconData>,
    /// The installed fonts, once something has needed the list.
    system_fonts: Option<fonts::System>,
    font_filter: String,
    /// Why the chosen font is not in use, if it is not.
    font_problem: Option<String>,
    /// The size fish names are drawn at, and the cell size and font it was worked out for.
    name_fit: Option<((f32, String), f32)>,
    /// Keeps the window the size of its contents.
    fit: WindowFit,
    settings_open: bool,
    /// The last room whose pools were shown.
    room: String,
    /// A right-click this frame went to a fish, and is not for Settings.
    cleared_fish: bool,
    /// The cells drawn this frame, which the window's background is left out from behind.
    cell_rects: Vec<Rect>,
    /// The hotkey being set, while its key is waited for.
    capture: Option<Capture>,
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
            #[cfg(feature = "memory")]
            Source::Game(wasm) => {
                crate::source::spawn_reader(wasm, shared.clone(), notify.clone());
            }
            #[cfg(feature = "memory")]
            Source::Demo => crate::source::spawn_demo(shared.clone(), notify.clone()),
            #[cfg(not(feature = "memory"))]
            Source::Hand => shared.lock().unwrap().link = Link::Hand,
        }
        let (actions_tx, actions_rx) = mpsc::channel();
        let mut bindings = Bindings::new();
        bindings.rebind(&config.hotkeys, &actions_tx, &notify);
        apply_window_level(ctx, config.view.always_on_top);

        ctx.set_visuals(egui::Visuals::dark());
        // Ctrl with + or - may be somebody's hotkey, and cell and text sizes are settings.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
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
            icons: Icons::default(),
            window_icon: window_icon(),
            system_fonts,
            font_filter: String::new(),
            font_problem,
            name_fit: None,
            fit: WindowFit::default(),
            settings_open,
            room: String::new(),
            cleared_fish: false,
            cell_rects: Vec::new(),
            capture: None,
        }
    }

    fn snapshot(&self) -> Snapshot {
        let t = self.shared.lock().unwrap();
        Snapshot {
            link: t.link.clone(),
            scene: t.fishing_in().to_owned(),
            rod: t.rod,
            rod_off: t.rod_off(),
            lure: t.lure,
            caught: t.caught,
            marks: t.marks,
            left: t.left,
            casts: t.casts,
            line_is_out: t.line_running(),
            line_out: t.line_out(),
        }
    }

    fn act(&mut self, action: Action) {
        logfile::write(&format!("hotkey pressed: {action:?}"));
        match action {
            Action::ClearMarks => self.shared.lock().unwrap().unmark_all(),
            Action::AddCast => self.shared.lock().unwrap().casts += 1,
            Action::ResetCasts => self.shared.lock().unwrap().reset_casts(),
            other => self.config.view.apply(other),
        }
    }

    /// Tells the view about a change of room. Only of room: a group picked since stays while the
    /// rod is put away and equipped again in the same one.
    fn follow_room(&mut self, scene: &str) {
        if !scene.is_empty() && scene != self.room {
            self.room = scene.to_owned();
            self.config.view.enter_room(scene);
        }
    }

    /// Times caught, with a click-mark counting as once while the reader has nothing.
    fn count(&self, snap: &Snapshot, fish: usize) -> u32 {
        match &snap.caught {
            Some(counts) => counts[fish],
            None => snap.marks[fish],
        }
    }

    /// Times caught for the "x2": the fish left lying count too.
    fn times(&self, snap: &Snapshot, fish: usize) -> u32 {
        state::times(snap.caught.as_ref(), &snap.marks, &snap.left, fish)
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

    /// The strip along the top: a dot (green = in a save, blue = in a save without the rod
    /// equipped, yellow = at the menu, red = no game or no reader, grey = a build without memory
    /// reading) and the counts. No status wording - what is going on is in the log file.
    /// Returns whether the dot was clicked, which opens Settings, and the least width the strip
    /// can do with.
    fn status_bar(&mut self, ui: &mut Ui, snap: &Snapshot) -> (bool, f32) {
        let (view, colors) = (&self.config.view, &self.config.view.colors);
        // AVAILABLE and CAUGHT are about the room Hornet is in: of the fish its pools can give,
        // how many are still needed (and bite on the lure that is on) and how many are already
        // caught. Fish left out for their lure are in none of them. TOTAL is everything caught
        // of the fish in play, which are what its goal is counted from.
        let counted = || (0..FISH_COUNT).filter(|i| !view.excluded(*i));
        let here = |i: &usize| FISH[*i].in_scene(&snap.scene);
        let bites = |i: &usize| catchable(*i, &snap.scene, snap.lure);
        let is_caught = |i: &usize| self.count(snap, *i) > 0;
        let available = counted().filter(bites).filter(|i| !is_caught(i)).count();
        let caught = counted().filter(here).filter(is_caught).count();
        let total = view.fish_in_play().iter().filter(|i| is_caught(i)).count();
        let out_of = view.goal();
        let rare = counted().filter(|i| view.is_rare(*i));
        let (rare_caught, rare) = (rare.clone().filter(is_caught).count(), rare.count());

        let font = FontId::new(view.text.counter_size, fonts::family());
        let lay_out = |text: String, color: Rgb| {
            ui.painter().layout_no_wrap(text, font.clone(), color.color())
        };
        let time = format!("TIME: {}", clock(snap.line_out));
        let mut counts = Vec::new();
        for (shown, label, color) in [
            (view.show_casts, format!("CASTS: {}", snap.casts), colors.casts_text),
            (
                MEMORY && view.show_time && view.time_mode == TimeMode::Always,
                time.clone(),
                colors.time_text,
            ),
            (
                MEMORY && view.show_available,
                format!("AVAILABLE: {available}"),
                colors.available_text,
            ),
            (MEMORY && view.show_caught, format!("CAUGHT: {caught}"), colors.caught_text),
            (view.rare_fish, format!("RARE: {rare_caught}/{rare}"), colors.rare),
            (view.show_total, format!("TOTAL: {total}"), colors.total_text),
        ] {
            if shown {
                counts.push(lay_out(label, color));
            }
        }
        let mut goal =
            view.show_total.then(|| lay_out(format!("TOTAL: {total}/{out_of}"), colors.total_text));
        // "End of Run": with every fish caught the counts have nothing left to say, and the
        // time takes their place.
        let ended = view.time_mode == TimeMode::EndOfRun && total >= out_of;
        if MEMORY && view.show_time && ended {
            counts = vec![lay_out(time, colors.time_text)];
            goal = None;
        }
        // The clock runs between catches, when nothing else repaints the window.
        if MEMORY
            && view.show_time
            && snap.line_is_out
            && (ended || view.time_mode == TimeMode::Always)
        {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }

        // The dot is as tall as the capitals beside it.
        let caps = caps(ui.painter(), &font);
        let dot_size = caps.span() + 2.0 * DOT_MARGIN;
        let gap = STRIP_GAP * font.size;
        let widths: Vec<f32> = counts.iter().map(|g| g.size().x).collect();
        let goal_width = goal.as_ref().map(|g| g.size().x);
        let fit = StripFit::new(ui.available_width(), dot_size, gap, &widths, goal_width);
        if fit.goal
            && let (Some(last), Some(goal)) = (counts.last_mut(), goal)
        {
            *last = goal;
        }

        let outline = Outline { width: view.text.outline, color: colors.outline.color() };
        let row = counts.iter().map(|g| g.size().y).fold(dot_size, f32::max) + outline.width;
        let size = Vec2::new(ui.available_width(), row * fit.lines.len() as f32);
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());

        // Where a line's text goes for its capitals to be in the middle of it, on a whole pixel
        // as the text will be, so that the dot lines up with what is drawn.
        let scale = ui.ctx().pixels_per_point();
        let text_top = |line: usize| {
            let middle = area.top() + row * (line as f32 + 0.5);
            ((middle - caps.center()) * scale).round() / scale
        };
        let dot = Rect::from_center_size(
            egui::pos2(area.left() + dot_size / 2.0, text_top(0) + caps.center()),
            Vec2::splat(dot_size),
        );
        let radius = caps.span() / 2.0;
        let color = match snap.link {
            // In a save whose catches cannot be read: the grid is not the journal, and green
            // would say it is.
            Link::Attached if snap.caught.is_none() => DISCONNECTED,
            Link::Attached | Link::Unmapped if snap.rod == Some(false) => NO_ROD,
            Link::Attached | Link::Unmapped | Link::Demo => CONNECTED,
            Link::Menu => IN_MENU,
            #[cfg(not(feature = "memory"))]
            Link::Hand => BY_HAND,
            Link::Starting | Link::Waiting | Link::Attaching | Link::Failed(_) => DISCONNECTED,
        };
        // The outline reaches into the strip's margin.
        let painter = ui.painter().with_clip_rect(area.expand(MAX_OUTLINE));
        if outline.width > 0.0 {
            painter.circle_filled(dot.center(), radius + outline.width, outline.color);
        }
        painter.circle_filled(dot.center(), radius, color);
        let clicked = ui.interact(dot, ui.scope_id().with("dot"), Sense::click()).clicked();

        let paint = |galley: Arc<egui::Galley>, x: f32, line: usize| {
            outline.paint(&painter, egui::pos2(x, text_top(line)), galley);
        };
        let mut counts = counts.into_iter();
        for (n, &on_line) in fit.lines.iter().enumerate() {
            let mut right = area.right();
            let line: Vec<_> = counts.by_ref().take(on_line).collect();
            for galley in line.into_iter().rev() {
                right -= galley.size().x;
                paint(galley, right, n);
                right -= gap;
            }
        }
        (clicked, fit.min_width)
    }

    /// The visible fish: one unbroken grid, or a headed grid per group. Returns the width of
    /// the widest grid drawn (0 when there was nothing to draw).
    fn fish_grid(&mut self, ui: &mut Ui, snap: &Snapshot) -> f32 {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        if snap.rod_off && self.config.view.hide_without_rod {
            return 0.0;
        }
        let hide_caught = self.config.view.hide_caught;
        if !self.config.view.show_headers {
            // A fish is in several groups; in one grid it appears once.
            let groups = self.config.view.visible_groups(&snap.scene);
            let mut fish = self.config.view.visible_fish(&snap.scene);
            fish.retain(|&i| !(hide_caught && self.count(snap, i) > 0));
            return self.cells(ui, snap, &fish, &groups);
        }
        let mut width: f32 = 0.0;
        for group in self.config.view.visible_groups(&snap.scene) {
            let all: Vec<usize> = self.config.view.group_fish(group).collect();
            let caught = all.iter().filter(|&&i| self.count(snap, i) > 0).count();
            let total = all.len();
            let fish: Vec<usize> =
                all.into_iter().filter(|&i| !(hide_caught && self.count(snap, i) > 0)).collect();
            if fish.is_empty() {
                continue;
            }
            let (text, colors) = (&self.config.view.text, &self.config.view.colors);
            let outline = Outline { width: text.outline, color: colors.outline.color() };
            let font = FontId::new(text.heading_size, fonts::family());
            let caps = caps(ui.painter(), &font);
            let heading = ui.painter().layout(
                format!("{}  {caught}/{total}", GROUPS[group].name),
                font,
                colors.heading_text.color(),
                ui.available_width() - 2.0 * outline.width,
            );
            let room = Vec2::new(2.0, 1.0) * outline.width;
            let (area, _) = ui.allocate_exact_size(heading.size() + room, Sense::hover());
            // Centred by its capitals, as the strip is.
            let lines = heading.rows.len().max(1) as f32;
            let down = heading.size().y / lines / 2.0 - caps.center();
            outline.paint(ui.painter(), area.min + room / 2.0 + Vec2::new(0.0, down), heading);
            width = width.max(self.cells(ui, snap, &fish, &[group]));
        }
        width
    }

    /// The one size every fish name is drawn at: a fifth of the cell, brought down until the longest
    /// word of the longest name fits a cell's width and every name fits its height.
    /// One size for all keeps the grid even, and no name is ever broken inside a word.
    fn name_size(&mut self, ui: &Ui) -> f32 {
        let (view, text) = (&self.config.view, &self.config.view.text);
        let key = (view.cell_size, text.font.clone());
        if let Some((cached, size)) = &self.name_fit
            && *cached == key
        {
            return *size;
        }
        let room = view.cell_size - 2.0 * NAME_MARGIN;
        let start = (view.cell_size / 5.0).clamp(MIN_NAME_SIZE, 40.0);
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
    /// Returns the width the window should have for it: the grid's own, or a full row's when the
    /// view follows the room. Otherwise a room with one fish would shrink the window to one cell,
    /// and on fit-to-window it would then stay that narrow.
    fn cells(&mut self, ui: &mut Ui, snap: &Snapshot, fish: &[usize], groups: &[usize]) -> f32 {
        if fish.is_empty() {
            return 0.0;
        }
        let name_size = self.name_size(ui);
        self.icons.fit(ui.ctx(), self.config.view.cell_size);
        let view = &self.config.view;
        let (cell, gap, colors) = (view.cell_size, view.gap, view.colors.clone());
        let (show_dupes, dupes_size) = (view.show_dupes, view.text.dupes_size);
        let outline = view.text.outline;
        let outlines = view.cell_outlines;
        let border = egui::Stroke::new((cell / 16.0).round().max(2.0), Color32::WHITE);
        let pitch = cell + gap;
        let columns = match view.columns {
            // The 0.01 is for a window already fitted to a whole number of cells: rounding in
            // its width must not cost it the last column.
            0 => (((ui.available_width() + gap + 0.01) / pitch).floor() as usize).max(1),
            n => n,
        };
        let rows = fish.len().div_ceil(columns);
        let size =
            Vec2::new(columns.min(fish.len()) as f32 * pitch - gap, rows as f32 * pitch - gap);
        // One widget for the whole grid: with group headings the same fish is drawn in several
        // grids, so a widget per fish would give several the same id.
        let (area, response) = ui.allocate_exact_size(size, Sense::click());
        let pointer = response.interact_pointer_pos();
        let clicked = response.clicked().then_some(pointer).flatten();
        let marking_rare = self.config.view.rare_fish && ui.input(|i| i.modifiers.shift);
        let right_clicked = response.secondary_clicked().then_some(pointer).flatten();

        for (n, &i) in fish.iter().enumerate() {
            let offset = Vec2::new((n % columns) as f32 * pitch, (n / columns) as f32 * pitch);
            let rect = Rect::from_min_size(area.min + offset, Vec2::splat(cell));
            let count = self.count(snap, i);
            let view = &self.config.view;
            let state = if count > 0 {
                colors.caught
            } else if catchable(i, &snap.scene, snap.lure) {
                colors.here
            } else {
                view.needed_cell(i, groups)
            };
            if ui.is_rect_visible(rect) {
                let line = |rect: Rect, color: Rgb| {
                    let stroke = egui::Stroke { color: color.color(), ..border };
                    let inside = egui::StrokeKind::Inside;
                    ui.painter().rect_stroke(rect, CornerRadius::ZERO, stroke, inside);
                };
                // As outlines the state is a line around the cell, and what is inside it is the
                // window's background, which is then not left out from behind this cell.
                let (behind, inner) = if outlines {
                    (colors.background, rect.shrink(border.width))
                } else {
                    ui.painter().rect_filled(rect, CornerRadius::ZERO, view.cell_fill(state));
                    self.cell_rects.push(rect);
                    (state, rect)
                };
                paint_cell(ui, rect, &FISH[i], self.icons.get(i), behind, name_size);
                if outlines {
                    line(rect, state);
                }
                if view.is_rare(i) {
                    line(inner, colors.rare);
                }
                let times = self.times(snap, i);
                if show_dupes && times > 1 {
                    paint_dupes(ui, inner, behind, times, dupes_size, outline);
                }
            }
            let on_this = |at: Option<egui::Pos2>| at.is_some_and(|at| rect.contains(at));
            if marking_rare && on_this(clicked) {
                self.config.view.toggle_rare(i);
            } else if snap.caught.is_none() && on_this(clicked) {
                self.shared.lock().unwrap().mark(i);
            }
            // With nothing to clear it opens Settings if that is the only way in, and otherwise
            // does nothing: one right-click too many should not open a window mid-run.
            let only_way_in = !self.config.view.show_status;
            if snap.caught.is_none() && on_this(right_clicked) && (count > 0 || !only_way_in) {
                self.shared.lock().unwrap().unmark(i);
                self.cleared_fish = true;
            }
        }
        if self.config.view.follows_room() { columns as f32 * pitch - gap } else { size.x }
    }

    fn settings(&mut self, ui: &mut Ui) {
        self.take_captured(ui);
        ui.label(format!("FishSplit {VERSION} ({BUILD_DATE}){BUILD}"));
        let section = |ui: &mut Ui, title: &str, app: &mut Self, body: fn(&mut Self, &mut Ui)| {
            egui::CollapsingHeader::new(RichText::new(title).strong())
                // Tests draw every section, to find two widgets with one id.
                .open(cfg!(test).then_some(true))
                .show(ui, |ui| body(app, ui));
        };
        section(ui, "Counters", self, Self::counter_settings);
        section(ui, "Hotkeys", self, Self::hotkey_settings);
        section(ui, "Groups", self, Self::group_settings);
        section(ui, "Display", self, Self::display_settings);
        section(ui, "Text", self, Self::text_settings);
        section(ui, "Color", self, Self::color_settings);
        section(ui, "About", self, Self::about);
    }

    fn counter_settings(&mut self, ui: &mut Ui) {
        let view = &mut self.config.view;
        // These are about the room Hornet is in, which only the game can say.
        if MEMORY {
            ui.checkbox(&mut view.show_available, "AVAILABLE").on_hover_text(
                "Fish this room can give that you still need, on the lure you have on",
            );
            ui.checkbox(&mut view.show_caught, "CAUGHT")
                .on_hover_text("Fish this room can give that you already have");
        }
        ui.horizontal(|ui| {
            ui.checkbox(&mut view.show_total, "TOTAL, out of")
                .on_hover_text("Everything caught so far");
            // Shown as it counts, which is no more than the fish in play; the number asked for
            // is only changed by hand.
            let (mut goal, most) = (view.goal(), view.fish_in_play().len().max(1));
            if ui.add(egui::DragValue::new(&mut goal).range(1..=most)).changed() {
                view.total_goal = goal;
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut view.show_casts, "CASTS")
                .on_hover_text("Times the line has been thrown");
            if ui.button("Reset").on_hover_text("Also the time the line has been out").clicked() {
                self.shared.lock().unwrap().reset_casts();
            }
        });
        if MEMORY {
            let time = clock(self.shared.lock().unwrap().line_out());
            ui.horizontal(|ui| {
                ui.checkbox(&mut view.show_time, format!("TIME ({time})"))
                    .on_hover_text("Time spent with line out");
                for (mode, label, hint) in [
                    (TimeMode::Always, "Always", "A count of its own in the bar"),
                    (
                        TimeMode::EndOfRun,
                        "End of Run",
                        "In place of the counts, once TOTAL reaches the number it is out of",
                    ),
                ] {
                    ui.add_enabled_ui(view.show_time, |ui| {
                        ui.selectable_value(&mut view.time_mode, mode, label).on_hover_text(hint);
                    });
                }
            });
        }
        ui.horizontal(|ui| {
            ui.checkbox(&mut view.rare_fish, "RARE").on_hover_text(
                "Shift+click a fish to mark it as rare. Marked fish get a border, and RARE \
                 counts how many of them are caught",
            );
            if ui.add_enabled(!view.rare.is_empty(), egui::Button::new("Unmark all")).clicked() {
                view.rare.clear();
            }
        });
        // Every catch of a fish after its first.
        let dupes: u32 = {
            let t = self.shared.lock().unwrap();
            (0..FISH_COUNT).fold(0, |sum, fish| sum.saturating_add(t.times(fish).saturating_sub(1)))
        };
        ui.checkbox(&mut view.show_dupes, format!("DUPES ({dupes})"))
            .on_hover_text("x2 on a fish caught more than once; the number here is how many extra catches there are in all");
        if !MEMORY {
            let clear = ui.button("Clear all click-marks").on_hover_text(
                "Click a fish for each catch, which adds a cast; right-click it to clear it",
            );
            if clear.clicked() {
                self.shared.lock().unwrap().unmark_all();
            }
        }
    }

    fn hotkey_settings(&mut self, ui: &mut Ui) {
        egui::Grid::new("hotkeys").num_columns(3).show(ui, |ui| {
            for (label, action) in [
                ("Next group", Action::NextGroup),
                ("Previous group", Action::PrevGroup),
                ("Clear click-marks", Action::ClearMarks),
                ("Add one to the cast counter", Action::AddCast),
                ("Reset the cast counter", Action::ResetCasts),
            ] {
                ui.label(label);
                self.hotkey_button(ui, action);
                ui.end_row();
            }
        });
        for problem in &self.bindings.problems {
            ui.colored_label(Color32::LIGHT_RED, problem);
        }
    }

    fn group_settings(&mut self, ui: &mut Ui) {
        let view = &mut self.config.view;
        ui.horizontal(|ui| {
            for (label, ticked) in [("Tick all", true), ("Untick all", false)] {
                if ui.button(label).clicked() {
                    view.select_all(ticked);
                }
            }
        });
        for (group, info) in GROUPS.iter().enumerate() {
            let mut ticked = view.is_selected(group);
            let tick = ui.checkbox(&mut ticked, info.name).on_hover_text(info.scenes.join(", "));
            if tick.changed() {
                if ticked {
                    view.selected.insert(info.id.to_owned());
                } else {
                    view.selected.remove(info.id);
                }
            }
        }
    }

    fn display_settings(&mut self, ui: &mut Ui) {
        let view = &mut self.config.view;
        ui.horizontal(|ui| {
            ui.label("Show Groups");
            for (mode, label, hint) in [
                (Mode::All, "All", "Every ticked group"),
                (
                    Mode::Single,
                    "Single",
                    "One group; the next/previous group hotkeys change it. Entering a room with \
                     pools while the Linecaster is equipped shows all of that room's",
                ),
            ] {
                ui.selectable_value(&mut view.mode, mode, label).on_hover_text(hint);
            }
        });
        if MEMORY {
            ui.add_enabled_ui(view.mode == Mode::All, |ui| {
                ui.checkbox(&mut view.only_room, "Show only the current room")
                    .on_hover_text("Its ticked groups, while the Linecaster is equipped");
            });
            ui.checkbox(&mut view.hide_without_rod, "Hide program while Linecaster is unequipped")
                .on_hover_text("The fish, the counts and the dot");
        }
        ui.checkbox(&mut view.hide_caught, "Hide fish once caught");
        ui.checkbox(&mut view.exclude_lava, "Exclude lava fish");
        ui.checkbox(&mut view.exclude_lifeblood, "Exclude Lifeblood fish");
        ui.checkbox(&mut view.show_headers, "Group headings")
            .on_hover_text("Each group on its own rows, under its name");
        ui.checkbox(&mut view.show_status, "Status bar").on_hover_text(
            "The dot and the counts along the top. With it hidden, right-click the window for \
             Settings",
        );
        ui.add(egui::Slider::new(&mut view.cell_size, 24.0..=128.0).text("Cell size"));
        ui.add(egui::Slider::new(&mut view.columns, 0..=FISH_COUNT).text("Per row"))
            .on_hover_text("0 fits as many as the window is wide");
        ui.add(egui::Slider::new(&mut view.gap, 0.0..=8.0).text("Gap"));
        ui.add(
            egui::Slider::new(&mut view.transparency, 0..=100)
                .suffix("%")
                .text("Background Transparency"),
        );
        ui.checkbox(&mut view.cell_outlines, "Cell colors as outlines");
        ui.add_enabled(
            !view.cell_outlines,
            egui::Slider::new(&mut view.cell_transparency, 0..=100)
                .suffix("%")
                .text("Cell Transparency"),
        );
        ui.checkbox(&mut view.area_theme, "Area theme")
            .on_hover_text("Fish not caught have the colour of their area");
        ui.checkbox(&mut view.always_on_top, "Always on top");
    }

    fn text_settings(&mut self, ui: &mut Ui) {
        let text = &mut self.config.view.text;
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
        for (size, label) in [
            (&mut text.counter_size, "Counts"),
            (&mut text.heading_size, "Group headings"),
            (&mut text.dupes_size, "Dupe counter"),
        ] {
            ui.add(egui::Slider::new(size, 6.0..=72.0).text(label));
        }
        ui.add(
            egui::Slider::new(&mut text.outline, 0.0..=MAX_OUTLINE).step_by(0.5).text("Outline"),
        )
        .on_hover_text("Around text drawn on the background; 0 for none");
    }

    fn color_settings(&mut self, ui: &mut Ui) {
        let colors = &mut self.config.view.colors;
        egui::Grid::new("colors").num_columns(2).show(ui, |ui| {
            for (label, color) in [
                ("Window background", &mut colors.background),
                ("Not caught", &mut colors.needed),
                ("Caught", &mut colors.caught),
                ("Can be caught in this room", &mut colors.here),
                ("AVAILABLE text", &mut colors.available_text),
                ("CAUGHT text", &mut colors.caught_text),
                ("TOTAL text", &mut colors.total_text),
                ("CASTS text", &mut colors.casts_text),
                ("TIME text", &mut colors.time_text),
                ("Rare fish border and RARE text", &mut colors.rare),
                ("Group heading text", &mut colors.heading_text),
                ("Text outline", &mut colors.outline),
            ] {
                ui.label(label);
                ui.color_edit_button_srgb(&mut color.0);
                ui.end_row();
            }
        });
    }

    fn about(&mut self, ui: &mut Ui) {
        for (what, path) in [("Settings", config::path()), ("Log", logfile::path())] {
            if let Some(path) = path {
                ui.label(format!("{what}: {}", path.display()));
            }
        }
    }
}

/// A hotkey waiting for its key to be pressed.
struct Capture {
    action: Action,
    /// When Settings stopped being the window in front, if it has.
    unfocused: Option<f64>,
}

/// Longer than X11 takes the focus away for as it hands a pressed key to the hook.
const CAPTURE_GRACE: f64 = 0.3;

/// Setting hotkeys by pressing them.
impl App {
    fn hotkey_button(&mut self, ui: &mut Ui, action: Action) {
        let key = *self.config.hotkeys.slot(action);
        let waiting = self.capture.as_ref().is_some_and(|c| c.action == action);
        let text = match key {
            _ if waiting => "Press a key...".to_owned(),
            Some(key) => self.bindings.label(key),
            None => "none".to_owned(),
        };
        let button = egui::Button::new(text).selected(waiting).min_size(Vec2::new(150.0, 0.0));
        if ui.add_enabled(self.bindings.available(), button).clicked() {
            if waiting {
                self.stop_capture();
            } else {
                // Or a captured Space or Enter would also press the button that has the focus.
                if let Some(focused) = ui.memory(|m| m.focused()) {
                    ui.memory_mut(|m| m.surrender_focus(focused));
                }
                self.bindings.capture(&self.notify);
                self.capture = Some(Capture { action, unfocused: None });
            }
        }
        if key.is_some() && ui.button("Clear").clicked() {
            *self.config.hotkeys.slot(action) = None;
            self.stop_capture();
        }
    }

    /// Sets the hotkey being captured once its key is pressed. Gives up when Settings is no
    /// longer in front, or the first key pressed in the game would become the hotkey.
    fn take_captured(&mut self, ui: &Ui) {
        let Some(capture) = &mut self.capture else { return };
        if let Some(key) = self.bindings.captured() {
            if key != KeyCode::Escape.into() {
                *self.config.hotkeys.slot(capture.action) = Some(key);
            }
            self.stop_capture();
        } else if ui.input(|i| i.viewport().focused) == Some(false) {
            let now = ui.input(|i| i.time);
            if now - *capture.unfocused.get_or_insert(now) >= CAPTURE_GRACE {
                self.stop_capture();
            } else {
                let wait = Duration::from_secs_f64(CAPTURE_GRACE);
                ui.request_repaint_after_for(wait, egui::ViewportId::ROOT);
            }
        } else {
            capture.unfocused = None;
        }
    }

    fn stop_capture(&mut self) {
        if self.capture.take().is_some() {
            self.bindings.rebind(&self.config.hotkeys, &self.actions_tx, &self.notify);
        }
    }
}

impl eframe::App for App {
    /// Nothing under the panels, which fill the window: what they let through is the desktop.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        while let Ok(action) = self.actions_rx.try_recv() {
            self.act(action);
        }
        let snap = self.snapshot();
        self.follow_room(&snap.scene);
        let ctx = ui.ctx().clone();

        let view = &self.config.view;
        let fill = view.see_through(view.colors.background);
        let mut strip_size = Vec2::ZERO;
        // Nothing but the background, at the size the window had, so that it does not jump
        // about as the rod goes on and off.
        let hidden = snap.rod_off && self.config.view.hide_without_rod;
        if self.config.view.show_status && !hidden {
            let strip = egui::Frame::new()
                .fill(fill)
                .inner_margin(egui::Margin::symmetric(STRIP_MARGIN, 2));
            let panel = egui::Panel::top("status")
                .frame(strip)
                .resizable(false)
                .show_separator_line(false)
                .show(ui, |ui| self.status_bar(ui, &snap));
            let (dot_clicked, min_width) = panel.inner;
            strip_size =
                Vec2::new(min_width + 2.0 * f32::from(STRIP_MARGIN), panel.response.rect.height());
            self.settings_open |= dot_clicked;
        }
        self.cleared_fish = false;
        self.cell_rects.clear();
        let central = egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            let (area, background) = (ui.max_rect(), ui.painter().add(egui::Shape::Noop));
            let grid = egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| self.fish_grid(ui, &snap));
            // Only around the cells: see-through cells on a see-through background would come out
            // more solid than it.
            let around = around(area, &self.cell_rects)
                .into_iter()
                .map(|rect| egui::Shape::rect_filled(rect, CornerRadius::ZERO, fill));
            ui.painter().set(background, egui::Shape::Vec(around.collect()));
            grid
        });
        // Read from the window's input, not from a widget's response: the grid's widget takes
        // every click over the cells, so one on the panel behind them would never see it.
        if ui.input(|i| i.pointer.secondary_clicked()) && !self.cleared_fish {
            self.settings_open = true;
        }
        let grid = central.inner;
        if !hidden {
            self.fit.update(&ctx, strip_size, Vec2::new(grid.inner, grid.content_size.y));
        }

        // Its own window: the tally's is only as big as its cells.
        if self.settings_open {
            let window = egui::ViewportBuilder::default()
                .with_title("FishSplit - Settings")
                .with_icon(self.window_icon.clone())
                .with_transparent(false)
                .with_inner_size([440.0, 680.0]);
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("settings"),
                window,
                |ui, _| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        // Full width, or the scroll bar sits against the text and moves with it.
                        egui::ScrollArea::vertical()
                            .auto_shrink(false)
                            .show(ui, |ui| self.settings(ui));
                    });
                    if ui.ctx().input(|i| i.viewport().close_requested()) {
                        self.settings_open = false;
                    }
                },
            );
        }
        if !self.settings_open {
            self.stop_capture();
        }

        self.commit(&ctx);
    }
}

/// The parts of `area` outside all of `holes`, which do not overlap each other.
fn around(area: Rect, holes: &[Rect]) -> Vec<Rect> {
    let mut edges = vec![area.top(), area.bottom()];
    edges.extend(holes.iter().flat_map(|h| [h.top(), h.bottom()]));
    edges.retain(|&y| area.y_range().contains(y));
    edges.sort_by(f32::total_cmp);
    edges.dedup();
    let mut parts = Vec::new();
    // Between two edges next to each other, every hole is there from top to bottom or not at all.
    for band in edges.windows(2) {
        let (top, bottom) = (band[0], band[1]);
        let mut row: Vec<_> =
            holes.iter().filter(|h| h.top() <= top && h.bottom() >= bottom).collect();
        row.sort_by(|a, b| a.left().total_cmp(&b.left()));
        let mut left = area.left();
        let ends = row.iter().map(|h| (h.left(), h.right()));
        for (start, end) in ends.chain([(area.right(), area.right())]) {
            if start.min(area.right()) > left {
                let corner = egui::pos2(start.min(area.right()), bottom);
                parts.push(Rect::from_min_max(egui::pos2(left, top), corner));
            }
            left = left.max(end);
        }
    }
    parts
}

/// What of the top strip there is room for. When it does not all fit on one line, things go in
/// this order: what TOTAL counts up to (it never changes), and then the counts take
/// more lines. A single count is never cut: the window has to be `min_width` for it.
#[derive(Debug, PartialEq)]
struct StripFit {
    goal: bool,
    /// How many counts are on each line. Always at least one line, for the dot.
    lines: Vec<usize>,
    min_width: f32,
}

impl StripFit {
    /// `available` is the strip's width. The rest are widths too: of the dot, of the gap between
    /// items, of each count, and (`goal`) of the last count, TOTAL, when written with its "/60".
    fn new(available: f32, dot: f32, gap: f32, counts: &[f32], goal: Option<f32>) -> Self {
        // A window sized for this very text can come out a fraction narrower.
        let fits = |width: f32| width <= available + 0.5;
        let spaced = |widths: &[f32]| widths.iter().map(|w| gap + w).sum::<f32>();
        // The first line starts with the dot; every other starts with a count.
        let min_width = counts
            .iter()
            .enumerate()
            .map(|(n, w)| if n == 0 { dot + gap + w } else { *w })
            .fold(dot, f32::max)
            .ceil();

        let short = dot + spaced(counts);
        let goal_width = goal.zip(counts.last()).map_or(0.0, |(with, without)| with - without);
        let one_line = |goal| Self { goal, lines: vec![counts.len()], min_width };
        if fits(short + goal_width) {
            return one_line(goal.is_some());
        }

        let mut lines = Vec::new();
        let (mut start, mut used) = (0, dot);
        for (n, width) in counts.iter().enumerate() {
            if n > start && !fits(used + gap + width) {
                lines.push(n - start);
                (start, used) = (n, *width);
            } else {
                used += gap + width;
            }
        }
        lines.push(counts.len() - start);
        Self { goal: false, lines, min_width }
    }
}

/// Sizes the window to its contents: exactly the grid's width and the strip plus the rows'
/// height, so no background shows beside or below the cells. Only a count in the strip that is
/// wider than the grid makes the window wider than it.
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

    /// `strip` is the top strip's least width and its height.
    fn update(&mut self, ctx: &egui::Context, strip: Vec2, grid: Vec2) {
        let (now, current, monitor) =
            ctx.input(|i| (i.time, i.content_rect().size(), i.viewport().monitor_size));
        if current != self.seen {
            (self.seen, self.seen_at) = (current, now);
            self.asked = None;
        }
        // Nothing to show (no fish in this view) keeps the width it had.
        let width = if grid.x > 0.0 { grid.x } else { current.x };
        let mut wanted = Vec2::new(width.max(strip.x), strip.y + grid.y);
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

/// What is in one fish's cell, over the state colour `fill`: its picture, or its name when
/// there is no picture.
fn paint_cell(
    ui: &Ui,
    rect: Rect,
    fish: &Fish,
    icon: Option<&egui::TextureHandle>,
    fill: Rgb,
    name_size: f32,
) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    match icon {
        Some(icon) => {
            // Already the size of the cell (`Icons::fit`): drawn pixel for pixel, on whole ones.
            let scale = ui.ctx().pixels_per_point();
            let size = icon.resolution_vec2() / scale;
            let corner = rect.center() - size / 2.0;
            let corner = (corner.to_vec2() * scale).round().to_pos2() / scale;
            let fitted = Rect::from_min_size(corner, size);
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
}

/// The "x2" in the corner of a fish caught more than once.
fn paint_dupes(ui: &Ui, rect: Rect, fill: Rgb, count: u32, size: f32, outline: f32) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let font = FontId::new(size, fonts::family());
    let galley = painter.layout_no_wrap(format!("x{count}"), font, fill.text());
    // The text is black or white to suit the cell, so the outline is the other one: it is the
    // picture behind that this has to stand out from, not a keyed background.
    let color = if fill.text() == Color32::BLACK { Color32::WHITE } else { Color32::BLACK };
    let pos = rect.right_bottom() - Vec2::splat(2.0) - galley.size();
    Outline { width: outline, color }.paint(&painter, pos, galley);
}

/// Where the capitals are in a line of text, from its top. The line's own middle is not theirs:
/// it has room for accents and descenders, in proportions that differ from font to font.
fn caps(painter: &egui::Painter, font: &FontId) -> egui::Rangef {
    let galley = painter.layout_no_wrap("H".to_owned(), font.clone(), Color32::WHITE);
    let ink = galley.mesh_bounds;
    if ink.is_finite() && ink.is_positive() { ink.y_range() } else { galley.rect.y_range() }
}

/// "4:07", or "1:04:07" from an hour up.
fn clock(time: Duration) -> String {
    let secs = time.as_secs();
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// A line around text, `width` thick; 0 for none.
#[derive(Clone, Copy)]
struct Outline {
    width: f32,
    color: Color32,
}

impl Outline {
    /// The text with its outline: copies of it in the outline's colour, shifted to every whole
    /// pixel within `width` and drawn under it.
    ///
    /// Text is drawn at whole pixels, each copy rounded on its own. Left to that, the outline
    /// comes out thicker on one side, so the text is put on a pixel first and every copy a whole
    /// number of pixels from it.
    fn paint(self, painter: &egui::Painter, pos: egui::Pos2, galley: Arc<egui::Galley>) {
        let scale = painter.ctx().pixels_per_point();
        let pos = (pos.to_vec2() * scale).round().to_pos2() / scale;
        for offset in outline_offsets(self.width * scale) {
            let at = pos + offset / scale;
            painter.galley_with_override_text_color(at, galley.clone(), self.color);
        }
        painter.galley(pos, galley, self.color);
    }
}

/// Every whole-pixel step from the middle of a circle to within `radius` pixels of it.
fn outline_offsets(radius: f32) -> impl Iterator<Item = Vec2> {
    let reach = radius.floor() as i32;
    (-reach..=reach)
        .flat_map(move |y| (-reach..=reach).map(move |x| Vec2::new(x as f32, y as f32)))
        .filter(move |offset| *offset != Vec2::ZERO && offset.length() <= radius)
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Shape, epaint::ClippedShape};

    use super::*;

    /// An app with nothing running behind it: no reader, no hotkey hook.
    fn app(ctx: &egui::Context) -> App {
        fonts::apply(ctx, "", &mut None).unwrap();
        let (actions_tx, actions_rx) = mpsc::channel();
        let mut config = Config::default();
        // An outline is many copies of the text, which the tests read back.
        config.view.text.outline = 0.0;
        App {
            config,
            saved: Config::default(),
            shared: Tracker::shared(),
            notify: Arc::new(|| {}),
            actions_tx,
            actions_rx,
            bindings: Bindings::default(),
            icons: Icons::default(),
            window_icon: window_icon(),
            system_fonts: None,
            font_filter: String::new(),
            font_problem: None,
            name_fit: None,
            fit: WindowFit::default(),
            settings_open: false,
            room: String::new(),
            cleared_fish: false,
            cell_rects: Vec::new(),
            capture: None,
        }
    }

    fn texts(shapes: &[ClippedShape]) -> Vec<String> {
        fn walk(shape: &Shape, out: &mut Vec<String>) {
            match shape {
                Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
                Shape::Text(text) => out.push(text.galley.text().to_owned()),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|s| walk(&s.shape, &mut out));
        out
    }

    /// Draws a few frames and returns the text on the last one. The screen is tall enough that
    /// nothing is scrolled out of sight.
    fn draw(ctx: &egui::Context, mut contents: impl FnMut(&mut Ui)) -> Vec<String> {
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 20_000.0));
        let mut last = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let mut output = ctx.run_ui(input, &mut contents);
            last = texts(&output.shapes);
            // egui panics if these are dropped unhandled.
            output.textures_delta.clear();
            // Debug builds of egui draw this over two widgets that share an id.
            let clash = last.iter().find(|t| t.contains("use of widget ID"));
            assert_eq!(clash, None);
        }
        last
    }

    /// A fish is in several groups, so with headings on it is drawn several times.
    #[test]
    fn group_headings_draw_without_id_clashes() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        app.config.view.show_headers = true;
        let snap = app.snapshot();
        let shown = draw(&ctx, |ui| {
            app.fish_grid(ui, &snap);
        });
        for group in &GROUPS {
            assert!(shown.iter().any(|t| t.starts_with(group.name)), "no {} heading", group.name);
        }
    }

    #[test]
    fn no_fish_show_without_the_rod_unless_asked_to() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let mut snap = app.snapshot();
        snap.rod_off = true;
        for mode in [Mode::All, Mode::Single] {
            app.config.view.mode = mode;
            for hide in [true, false] {
                app.config.view.hide_without_rod = hide;
                let mut width = 0.0;
                draw(&ctx, |ui| width = app.fish_grid(ui, &snap));
                assert_eq!(width == 0.0, hide);
            }
        }
    }

    #[cfg(feature = "memory")]
    #[test]
    fn following_the_room_keeps_the_window_width() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let snap = app.snapshot();
        let width = |app: &mut App| {
            let mut width = 0.0;
            draw(&ctx, |ui| width = app.cells(ui, &snap, &[0], &[]));
            width
        };
        let cell = app.config.view.cell_size;
        app.config.view.columns = 5;
        assert_eq!(width(&mut app), cell);
        app.config.view.only_room = true;
        assert_eq!(width(&mut app), 5.0 * cell);
    }

    #[test]
    fn settings_draw_without_id_clashes() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        app.config.view.area_theme = true;
        draw(&ctx, |ui| app.settings(ui));
    }

    #[test]
    fn the_background_fills_what_the_cells_leave() {
        let rect =
            |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(egui::pos2(x, y), Vec2::new(w, h));
        let area = rect(0.0, 0.0, 10.0, 10.0);
        assert_eq!(around(area, &[]), [area]);
        assert!(around(area, &[area]).is_empty());
        // A row of two cells with a gap, and one scrolled half out of the top.
        let cells = [rect(0.0, 4.0, 4.0, 4.0), rect(5.0, 4.0, 4.0, 4.0), rect(0.0, -2.0, 4.0, 4.0)];
        let parts = around(area, &cells);
        let size: f32 = parts.iter().map(|r| r.area()).sum();
        assert_eq!(size, 100.0 - 16.0 - 16.0 - 8.0);
        for part in &parts {
            assert!(cells.iter().all(|c| !c.intersect(*part).is_positive()), "{part:?}");
        }
    }

    #[test]
    fn a_pressed_key_becomes_the_hotkey_and_escape_changes_nothing() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let press = |app: &mut App, key: &str| {
            let (pressed, capture) = mpsc::channel();
            app.bindings = Bindings::capturing_from(capture);
            app.capture = Some(Capture { action: Action::AddCast, unfocused: None });
            let shown = draw(&ctx, |ui| app.settings(ui));
            assert!(shown.iter().any(|t| t == "Press a key..."));
            pressed.send(key.parse().unwrap()).unwrap();
            let shown = draw(&ctx, |ui| app.settings(ui));
            assert!(app.capture.is_none() && app.bindings.captured().is_none());
            shown
        };
        let shown = press(&mut app, "Ctrl + Numpad1");
        assert!(shown.iter().any(|t| t == "Ctrl + Numpad 1"), "{shown:?}");
        press(&mut app, "Escape");
        assert_eq!(app.config.hotkeys.add_cast, Some("Ctrl + Numpad1".parse().unwrap()));
        assert_eq!(app.config.hotkeys.bindings().len(), 1);
    }

    #[test]
    fn a_group_picked_by_hand_lasts_until_the_next_room() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        app.config.view.mode = Mode::Single;
        app.follow_room("Greymoor_15");
        assert!(GROUPS[app.config.view.focus_index()].in_scene("Greymoor_15"));
        app.config.view.focus = "slab".into();
        // The rod put away, and equipped again.
        app.follow_room("");
        app.follow_room("Greymoor_15");
        assert_eq!(app.config.view.focus, "slab");
        app.follow_room("Bay_Island");
        assert_eq!(app.config.view.focus, "bay-blue-island");
    }

    #[cfg(feature = "memory")]
    #[test]
    fn each_count_can_be_turned_off_and_the_total_changed() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let snap = app.snapshot();
        let strip = |app: &mut App| {
            let mut shown = draw(&ctx, |ui| {
                app.status_bar(ui, &snap);
            });
            shown.retain(|t| !t.is_empty());
            shown
        };
        app.config.view.total_goal = 45;
        assert_eq!(strip(&mut app), ["TOTAL: 0/45", "CAUGHT: 0", "AVAILABLE: 0"]);
        app.config.view.show_total = false;
        app.config.view.show_available = false;
        assert_eq!(strip(&mut app), ["CAUGHT: 0"]);
        app.config.view.show_caught = false;
        app.config.view.show_casts = true;
        assert_eq!(strip(&mut app), ["CASTS: 0"]);
    }

    #[test]
    fn the_strip_sheds_the_goal_then_takes_more_lines() {
        // On one line: 14 for the dot, three counts of 50, each after a gap of 8, and 20 for
        // the goal.
        let fit = |available| StripFit::new(available, 14.0, 8.0, &[50.0; 3], Some(70.0));
        let strip =
            |goal, lines: &[usize]| StripFit { goal, lines: lines.to_vec(), min_width: 72.0 };
        assert_eq!(fit(208.0), strip(true, &[3]));
        assert_eq!(fit(207.0), strip(false, &[3]));
        assert_eq!(fit(188.0), strip(false, &[3]));
        assert_eq!(fit(187.0), strip(false, &[2, 1]));
        assert_eq!(fit(72.0), strip(false, &[1, 1, 1]));
        // Narrower than one count: the window is what has to give.
        assert_eq!(fit(10.0), strip(false, &[1, 1, 1]));
    }

    #[test]
    fn the_strip_manages_without_counts() {
        let fit = StripFit::new(20.0, 14.0, 8.0, &[], None);
        assert_eq!(fit, StripFit { goal: false, lines: vec![0], min_width: 14.0 });
    }

    #[test]
    fn a_save_whose_catches_cannot_be_read_does_not_get_a_green_dot() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let mut snap = app.snapshot();
        let mut dot = |snap: &Snapshot| {
            let input = egui::RawInput::default();
            let mut output = ctx.run_ui(input, |ui| {
                app.status_bar(ui, snap);
            });
            output.textures_delta.clear();
            let fill = output.shapes.iter().find_map(|clipped| match &clipped.shape {
                Shape::Circle(dot) => Some(dot.fill),
                _ => None,
            });
            fill.unwrap()
        };
        (snap.link, snap.rod, snap.caught) = (Link::Attached, Some(true), None);
        assert_eq!(dot(&snap), DISCONNECTED);
        snap.caught = Some([0; FISH_COUNT]);
        assert_eq!(dot(&snap), CONNECTED);
        snap.rod = Some(false);
        assert_eq!(dot(&snap), NO_ROD);
    }

    #[test]
    fn the_time_reads_as_a_clock() {
        let clock = |secs| clock(Duration::from_secs(secs));
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(247), "4:07");
        assert_eq!(clock(3847), "1:04:07");
    }

    #[cfg(feature = "memory")]
    #[test]
    fn with_every_fish_caught_the_counts_give_way_to_the_lines_time() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let mut snap = app.snapshot();
        let mut counts = [1; FISH_COUNT];
        counts[0] = 0;
        snap.caught = Some(counts);
        snap.line_out = Duration::from_secs(247);
        let all = Some([1; FISH_COUNT]);
        let mut strip = |show, mode, caught| {
            (app.config.view.show_time, app.config.view.time_mode) = (show, mode);
            snap.caught = caught;
            draw(&ctx, |ui| {
                app.status_bar(ui, &snap);
            })
        };
        let time = "TIME: 4:07".to_owned();
        // Off unless asked for, also at the end.
        assert!(!strip(false, TimeMode::EndOfRun, all).contains(&time));
        assert!(!strip(false, TimeMode::Always, all).contains(&time));
        // Always: one of the counts, from the start.
        let shown = strip(true, TimeMode::Always, Some(counts));
        assert!(shown.contains(&time) && shown.contains(&"TOTAL: 59/60".to_owned()));
        let shown = strip(true, TimeMode::Always, all);
        assert!(shown.contains(&time) && shown.contains(&"TOTAL: 60/60".to_owned()));
        // End of Run: nothing until every fish is caught, then nothing else.
        assert!(!strip(true, TimeMode::EndOfRun, Some(counts)).contains(&time));
        assert_eq!(strip(true, TimeMode::EndOfRun, all), [time]);
    }

    #[test]
    fn the_dot_and_the_counts_share_a_middle_and_a_height() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let snap = app.snapshot();
        // Only a count without a "/", which reaches below the capitals.
        app.config.view.show_total = false;
        app.config.view.show_casts = true;
        for size in [6.0, 14.0, 23.0, 72.0] {
            app.config.view.text.counter_size = size;
            let mut strip = Rect::NOTHING;
            let mut found = (None, None);
            for _ in 0..2 {
                let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(2000.0, 400.0));
                let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                let mut output = ctx.run_ui(input, |ui| {
                    app.status_bar(ui, &snap);
                    strip = ui.min_rect();
                });
                output.textures_delta.clear();
                for clipped in &output.shapes {
                    match &clipped.shape {
                        Shape::Circle(dot) => found.0 = Some((dot.center.y, 2.0 * dot.radius)),
                        Shape::Text(text) => {
                            let ink = text.galley.mesh_bounds.translate(text.pos.to_vec2());
                            found.1 = Some((ink.center().y, ink.height()));
                        }
                        _ => {}
                    }
                }
            }
            let ((dot, across), (text, height)) = (found.0.unwrap(), found.1.unwrap());
            // Round letters reach a little past the flat ones, above and below.
            assert!((dot - strip.center().y).abs() <= 1.0, "{size}: dot {dot} in {strip:?}");
            assert!((dot - text).abs() <= 1.0 + size * 0.1, "{size}: dot {dot}, text {text}");
            assert!((across - height).abs() <= 2.0 + size * 0.2, "{size}: {across}, {height}");
        }
    }

    #[cfg(feature = "memory")]
    #[test]
    fn a_narrow_strip_draws_only_what_fits() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let mut snap = app.snapshot();
        snap.scene = "Greymoor_15".into();
        let mut strip = |width: f32| {
            let mut min_width = 0.0;
            let shown = draw(&ctx, |ui| {
                ui.set_max_width(width);
                min_width = app.status_bar(ui, &snap).1;
            });
            (shown, min_width)
        };
        let (wide, min_width) = strip(800.0);
        assert!(wide.contains(&"TOTAL: 0/60".to_owned()));
        assert!(!wide.contains(&"Greymoor_15".to_owned()));
        let (narrow, same) = strip(min_width);
        assert_eq!(same, min_width);
        assert_eq!(narrow.len(), 3);
        assert!(narrow.contains(&"TOTAL: 0".to_owned()));
    }

    #[test]
    fn the_outline_is_the_same_on_every_side() {
        for radius in [0.0, 1.0, 1.5, 2.0, 3.75] {
            let offsets: Vec<Vec2> = outline_offsets(radius).collect();
            for o in &offsets {
                assert!(offsets.contains(&-*o) && offsets.contains(&Vec2::new(o.y, o.x)));
            }
            assert_eq!(offsets.is_empty(), radius == 0.0);
        }
    }

    /// Presses and releases a mouse button over the first fish. Returns whether the click was
    /// taken by the fish, rather than left to open Settings.
    fn click_first_fish(ctx: &egui::Context, app: &mut App, button: egui::PointerButton) -> bool {
        click_first_fish_holding(ctx, app, button, egui::Modifiers::NONE)
    }

    fn click_first_fish_holding(
        ctx: &egui::Context,
        app: &mut App,
        button: egui::PointerButton,
        modifiers: egui::Modifiers,
    ) -> bool {
        let pos = egui::pos2(20.0, 20.0);
        let mut taken = false;
        app.cleared_fish = false;
        for pressed in [None, Some(true), Some(false)] {
            let mut events =
                vec![egui::Event::ModifiersChanged(modifiers), egui::Event::PointerMoved(pos)];
            events.extend(pressed.map(|pressed| egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            }));
            let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 800.0));
            let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
            let snap = app.snapshot();
            let mut output = ctx.run_ui(input, |ui| {
                app.fish_grid(ui, &snap);
            });
            output.textures_delta.clear();
            taken |= app.cleared_fish;
        }
        taken
    }

    #[test]
    fn shift_click_marks_a_fish_as_rare_when_that_is_on() {
        use egui::{Modifiers, PointerButton::Primary};
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let strip = |app: &mut App| {
            let snap = app.snapshot();
            draw(&ctx, |ui| {
                app.status_bar(ui, &snap);
            })
        };
        // Off: a click is a click, whatever is held.
        click_first_fish_holding(&ctx, &mut app, Primary, Modifiers::SHIFT);
        assert!(app.config.view.rare.is_empty());
        assert_eq!(app.snapshot().marks[0], 1);
        assert!(!strip(&mut app).iter().any(|t| t.starts_with("RARE")));

        app.config.view.rare_fish = true;
        click_first_fish_holding(&ctx, &mut app, Primary, Modifiers::SHIFT);
        assert!(app.config.view.is_rare(0));
        // Marking is not catching.
        assert_eq!(app.snapshot().marks[0], 1);
        assert!(strip(&mut app).contains(&"RARE: 1/1".to_owned()));
        app.config.view.toggle_rare(1);
        assert!(strip(&mut app).contains(&"RARE: 1/2".to_owned()));
        click_first_fish_holding(&ctx, &mut app, Primary, Modifiers::SHIFT);
        assert!(!app.config.view.is_rare(0));
        assert!(strip(&mut app).contains(&"RARE: 0/1".to_owned()));
    }

    #[test]
    fn fish_are_counted_and_cleared_by_clicking() {
        use egui::PointerButton::{Primary, Secondary};
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        click_first_fish(&ctx, &mut app, Primary);
        click_first_fish(&ctx, &mut app, Primary);
        let snap = app.snapshot();
        assert_eq!((snap.marks[0], snap.casts), (2, 2));
        assert!(click_first_fish(&ctx, &mut app, Secondary));
        let snap = app.snapshot();
        assert_eq!((snap.marks[0], snap.casts), (0, 0));

        // With the strip hidden, a right-click on a fish with nothing to clear is for Settings.
        assert!(click_first_fish(&ctx, &mut app, Secondary));
        app.config.view.show_status = false;
        assert!(!click_first_fish(&ctx, &mut app, Secondary));

        // Catches read from the game are not to be clicked away, or added to.
        app.shared.lock().unwrap().caught = Some([1; FISH_COUNT]);
        click_first_fish(&ctx, &mut app, Primary);
        assert!(!click_first_fish(&ctx, &mut app, Secondary));
        assert_eq!(app.snapshot().casts, 0);
    }

    #[test]
    fn casts_can_be_counted_by_hand() {
        let mut app = app(&egui::Context::default());
        app.act(Action::AddCast);
        app.act(Action::AddCast);
        assert_eq!(app.snapshot().casts, 2);
        app.act(Action::ResetCasts);
        assert_eq!(app.snapshot().casts, 0);
    }

    #[cfg(not(feature = "memory"))]
    #[test]
    fn by_hand_the_strip_has_nothing_about_the_room() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        app.shared.lock().unwrap().mark(3);
        let snap = app.snapshot();
        let shown = draw(&ctx, |ui| {
            app.status_bar(ui, &snap);
        });
        assert_eq!(shown, ["TOTAL: 1/60"]);
    }

    #[test]
    fn fish_left_lying_show_as_dupes_of_a_fish_in_the_journal() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let mut snap = app.snapshot();
        let mut counts = [0; FISH_COUNT];
        counts[7] = 1;
        snap.caught = Some(counts);
        (snap.left[7], snap.left[8]) = (2, 1);
        let shown = draw(&ctx, |ui| {
            app.fish_grid(ui, &snap);
        });
        // The other one was never picked up, so the journal does not have it at all.
        assert_eq!(shown, ["x3"]);
    }

    #[cfg(feature = "memory")]
    #[test]
    fn fish_left_out_for_their_lure_are_not_drawn_or_counted() {
        use fish_data::Rod;
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let mut snap = app.snapshot();
        snap.caught = Some([1; FISH_COUNT]);
        app.config.view.show_headers = true;
        app.config.view.exclude_lava = true;
        app.config.view.exclude_lifeblood = true;
        let left = FISH.iter().filter(|f| !matches!(f.rod, Rod::Lava | Rod::Lifeblood)).count();
        let strip = draw(&ctx, |ui| {
            app.status_bar(ui, &snap);
        });
        assert!(strip.contains(&format!("TOTAL: {left}/{left}")), "{strip:?}");
        // A group of lava fish only has nothing left to show, and so no heading.
        let lava = GROUPS.iter().find(|g| g.fish.iter().all(|&i| FISH[i].rod == Rod::Lava));
        let headings = draw(&ctx, |ui| {
            app.fish_grid(ui, &snap);
        });
        assert!(!headings.iter().any(|t| t.starts_with(lava.unwrap().name)));
    }

    #[cfg(feature = "memory")]
    #[test]
    fn the_total_is_of_the_ticked_groups_whatever_is_on_screen() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let mut snap = app.snapshot();
        snap.caught = Some([1; FISH_COUNT]);
        // A room with a few fish, and only its groups on screen.
        snap.scene = "Greymoor_15".into();
        app.config.view.only_room = true;
        let mut total = |app: &mut App| {
            let shown = draw(&ctx, |ui| {
                app.status_bar(ui, &snap);
            });
            shown.into_iter().find(|t| t.starts_with("TOTAL")).unwrap()
        };
        assert_eq!(total(&mut app), "TOTAL: 60/60");
        app.config.view.mode = Mode::Single;
        app.config.view.focus = "slab".into();
        assert_eq!(total(&mut app), "TOTAL: 60/60");
        // Only unticking a group or leaving out a lure's fish brings it down.
        app.config.view.selected.retain(|id| !id.starts_with("lava"));
        let left = app.config.view.fish_in_play().len();
        assert!(left < FISH_COUNT);
        assert_eq!(total(&mut app), format!("TOTAL: {left}/{left}"));
    }

    #[test]
    fn as_outlines_the_background_is_behind_the_cells_too() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let snap = app.snapshot();
        let mut cells = |outlines| {
            app.config.view.cell_outlines = outlines;
            app.cell_rects.clear();
            draw(&ctx, |ui| {
                app.cell_rects.clear();
                app.fish_grid(ui, &snap);
            });
            app.cell_rects.len()
        };
        assert_eq!(cells(false), FISH_COUNT);
        assert_eq!(cells(true), 0);
    }

    #[test]
    fn the_dupe_counter_can_be_turned_off() {
        let ctx = egui::Context::default();
        let mut app = app(&ctx);
        let mut snap = app.snapshot();
        let mut counts = [1; FISH_COUNT];
        counts[7] = 3;
        snap.caught = Some(counts);
        let grid = |app: &mut App| {
            draw(&ctx, |ui| {
                app.fish_grid(ui, &snap);
            })
        };
        assert_eq!(grid(&mut app), ["x3"]);
        app.config.view.show_dupes = false;
        assert!(grid(&mut app).is_empty());
    }
}
