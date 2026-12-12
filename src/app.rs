use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Instant;

use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Id, Label, Mesh, Modal, Painter, PointerButton,
    Pos2, Rect as ERect, RichText, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions,
    Vec2,
};
use eframe::egui_wgpu;

use crate::age::{self, Age};
use crate::city::{self, Block, Camera, District, Morph, Part, Projection, StreetMap};

use crate::color::{self, OTHER, Palette, Rgb};
use crate::hidden::Hidden;
use crate::human_size;
use crate::i18n::{self, Lang, fill, t};
use crate::layout::{self, FolderTile, Item, Rect, Tile};
use crate::menubar;
use crate::photos;
use crate::render::{self, Raster};
use crate::render3d::{self, Scene};
use crate::scan::{self, Progress, ScanMsg};
use crate::tree::{NodeId, Tree};
use crate::volumes::{self, Volume};
use crate::watch::{self, Watch, WatchMsg};

const MIN_TILE_PX: f32 = 2.0;
const MIN_FOLDER_PT: f32 = 3.0;
const MAX_DEPTH: u8 = 4;
/// How long the city takes to move to a new view root.
const ZOOM_SECS: f64 = 0.6;
const DEFAULT_DEPTH: u8 = 2;
const LABEL_FONT: FontId = FontId::proportional(12.0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    /// `city` raises the folder layout into 3D buildings.
    Folders {
        depth: u8,
        city: bool,
        tint: Tint,
    },
    FileTypes,
}

/// What the folder view's colors say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tint {
    /// Each top-level folder its own hue.
    Folder,
    /// How long since anything inside was used, from `age`.
    Age,
}

impl View {
    fn folders(tint: Tint) -> Self {
        let city = prefs::city();
        View::Folders {
            depth: start_depth(city),
            city,
            tint,
        }
    }

    fn tint(self) -> Option<Tint> {
        match self {
            View::Folders { tint, .. } => Some(tint),
            View::FileTypes => None,
        }
    }
}

/// The depth each folder view starts from: 2D at `DEFAULT_DEPTH`, 3D at the
/// top level only.
fn start_depth(city: bool) -> u8 {
    if city { 1 } else { DEFAULT_DEPTH }
}

/// Whether the folders were last shown in 3D, kept beside the language
/// setting.
mod prefs {
    use std::path::PathBuf;

    fn file() -> Option<PathBuf> {
        Some(std::env::home_dir()?.join("Library/Application Support/lightdisks/dimensions"))
    }

    pub fn city() -> bool {
        file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .is_some_and(|s| s.trim() == "3d")
    }

    pub fn set_city(on: bool) {
        let Some(path) = file() else { return };
        let saved = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, if on { "3d" } else { "2d" }));
        if let Err(e) = saved {
            eprintln!("lightdisks: saving {}: {e}", path.display());
        }
    }
}

pub enum Phase {
    Picking,
    Scanning {
        root: PathBuf,
        rx: Receiver<ScanMsg>,
        progress: Progress,
        started: Instant,
        target: Target,
    },
    Ready(Box<Model>),
    Failed(String),
}

/// Where a finished scan goes.
pub enum Target {
    /// A new folder. The watch is started with the scan so deletions during
    /// it are not missed.
    Fresh { watch: Result<Watch, String> },
    /// The folder `dir` of an open scan, read again.
    Rescan { model: Box<Model>, dir: NodeId },
}

impl Target {
    fn finish(self, scan: Result<Tree, String>) -> Phase {
        match (self, scan) {
            (Target::Fresh { watch }, Ok(tree)) => Phase::Ready(Box::new(Model::new(tree, watch))),
            (Target::Fresh { .. }, Err(e)) => Phase::Failed(e),
            (Target::Rescan { mut model, dir }, Ok(tree)) => {
                model.graft(dir, tree);
                Phase::Ready(model)
            }
            (Target::Rescan { mut model, .. }, Err(e)) => {
                model.notice = Some(fill(t().rescan_failed, &[&e]));
                Phase::Ready(model)
            }
        }
    }

    fn cancel(self) -> Phase {
        match self {
            Target::Fresh { .. } => Phase::Picking,
            Target::Rescan { model, .. } => Phase::Ready(model),
        }
    }
}

pub struct Model {
    tree: Tree,
    /// The directory filling the treemap.
    root: NodeId,
    view: View,
    selected: Option<Item>,
    hovered: Option<Item>,
    confirm_trash: Option<NodeId>,
    notice: Option<String>,
    palette: Palette,
    hidden: Hidden,
    /// Bumped whenever the tree or `hidden` changes, so the cached layout is rebuilt.
    revision: u64,
    /// `age::last_used` as of the revision it was computed at, for Last used.
    used: Option<(u64, Vec<i64>)>,
    layout: Option<LayoutCache>,
    camera: Camera,
    transition: Option<Transition>,
    /// Deletions on disk; `None` when watching could not start.
    watch: Option<Watch>,
    /// Where the disk holding the scan is mounted, to find it in `App::volumes`.
    disk: Option<PathBuf>,
    /// LightPhotos.app, when installed.
    lightphotos: Option<PathBuf>,
}

/// The city moving to a new view root. `start` is in egui seconds.
struct Transition {
    morph: Morph,
    start: f64,
    pan_from: [f32; 2],
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct LayoutKey {
    root: NodeId,
    size_px: [usize; 2],
    revision: u64,
    view: View,
}

struct LayoutCache {
    key: LayoutKey,
    drawn: Drawn,
}

/// Folder tiles are laid out in points and painted as shapes each frame; file
/// tiles are laid out in pixels and shaded once into a texture.
enum Drawn {
    Folders {
        tiles: Vec<FolderTile>,
        fills: Vec<Rgb>,
    },
    FileTypes {
        tiles: Vec<Tile>,
        raster: Raster,
        texture: TextureHandle,
    },
    City {
        blocks: Vec<Block>,
        parts: Vec<Part>,
        /// Index into `parts` of each block's roof.
        roofs: Vec<Option<usize>>,
        scene: Arc<Scene>,
        world: Rect,
    },
}

pub struct App {
    phase: Phase,
    /// Mounted disks, kept fresh by `volumes_rx`.
    volumes: Vec<Volume>,
    volumes_rx: Receiver<Vec<Volume>>,
    help: bool,
    /// Whether the menu bar item is on; `None` when it can't be, outside a
    /// bundle or before macOS 13.
    menu_bar: Option<bool>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, path: Option<PathBuf>) -> Self {
        i18n::set(i18n::preferred());
        // Without a folder, scan the home folder; cancelling it shows the
        // start screen, which offers the disks and a folder picker.
        let phase = match path.or_else(std::env::home_dir) {
            Some(path) => start_scan(&cc.egui_ctx, path),
            None => Phase::Picking,
        };
        add_fallback_fonts(&cc.egui_ctx);
        style_buttons(&cc.egui_ctx);
        if let Some(state) = &cc.wgpu_render_state {
            render3d::install(state);
        }
        let ctx = cc.egui_ctx.clone();
        App {
            phase,
            volumes: Vec::new(),
            volumes_rx: volumes::spawn(move || ctx.request_repaint()),
            help: false,
            menu_bar: menubar::available().then(menubar::enabled),
        }
    }

    fn poll_scan(&mut self) {
        let Phase::Scanning { rx, progress, .. } = &mut self.phase else {
            return;
        };
        let scan = loop {
            match rx.try_recv() {
                Ok(ScanMsg::Progress(p)) => *progress = p,
                Ok(ScanMsg::Done(tree)) => break Ok(tree),
                Ok(ScanMsg::Failed(e)) => break Err(e),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    break Err(t().scan_stopped.into());
                }
            }
        };
        self.end_scan(|target| target.finish(scan));
    }

    /// Leaves the scanning phase for whatever `then` makes of its target.
    fn end_scan(&mut self, then: impl FnOnce(Target) -> Phase) {
        if let Phase::Scanning { target, .. } = std::mem::replace(&mut self.phase, Phase::Picking) {
            self.phase = then(target);
        }
    }
}

fn pick_folder() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(t().choose_folder_title)
        .pick_folder()
}

fn start_scan(ctx: &egui::Context, root: PathBuf) -> Phase {
    let repaint = ctx.clone();
    let watch = watch::spawn(&root, move || repaint.request_repaint())
        .map_err(|e| fill(t().not_watching, &[&e]));
    scan_into(ctx, root, Target::Fresh { watch })
}

/// Scans the folder in view again, to graft over it in `model`.
fn start_rescan(ctx: &egui::Context, model: Box<Model>) -> Phase {
    let dir = model.root;
    let root = model.tree.path(dir);
    scan_into(ctx, root, Target::Rescan { model, dir })
}

fn scan_into(ctx: &egui::Context, root: PathBuf, target: Target) -> Phase {
    let ctx = ctx.clone();
    let rx = scan::spawn(root.clone(), move || ctx.request_repaint());
    Phase::Scanning {
        root,
        rx,
        progress: Progress::default(),
        started: Instant::now(),
        target,
    }
}

/// egui's own fonts have no Chinese, Japanese or Korean glyphs, so the
/// system's fonts for them follow as fallbacks.
fn add_fallback_fonts(ctx: &egui::Context) {
    // Hiragino's glyphs sit high beside egui's Latin font, so they are
    // nudged down to share its baseline.
    const FONTS: [(&str, &str, f32); 2] = [
        (
            "hiragino-sans-gb",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            0.18,
        ),
        (
            "apple-sd-gothic-neo",
            "/System/Library/Fonts/AppleSDGothicNeo.ttc",
            0.0,
        ),
    ];
    let mut fonts = egui::FontDefinitions::default();
    for (name, path, y_offset_factor) in FONTS {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let data = egui::FontData::from_owned(bytes).tweak(egui::FontTweak {
            y_offset_factor,
            ..Default::default()
        });
        fonts.font_data.insert(name.into(), Arc::new(data));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.into());
        }
    }
    ctx.set_fonts(fonts);
}

/// A menu of the languages, each in its own name. A choice is saved for
/// later launches.
fn language_picker(ui: &mut egui::Ui) {
    let mut lang = i18n::current();
    egui::ComboBox::from_id_salt("language")
        .selected_text(lang.native_name())
        .show_ui(ui, |ui| {
            for choice in Lang::ALL {
                ui.selectable_value(&mut lang, choice, choice.native_name());
            }
        })
        .response
        .on_hover_text(t().language);
    if lang != i18n::current() {
        i18n::set(lang);
        // The choice still holds for this session if it cannot be saved.
        let _ = i18n::save(lang);
    }
}

/// Bigger buttons with rounder corners and softer fills than egui's defaults.
fn style_buttons(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.spacing.button_padding = Vec2::new(14.0, 7.0);
        style.spacing.interact_size.y = 32.0;
        style.spacing.item_spacing.x = 10.0;
        if let Some(font) = style.text_styles.get_mut(&egui::TextStyle::Button) {
            font.size = 15.0;
        }
        let dark = style.visuals.dark_mode;
        let w = &mut style.visuals.widgets;
        for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            state.corner_radius = 8.into();
        }
        let (rest, hover, press) = if dark {
            (
                Color32::from_gray(52),
                Color32::from_gray(66),
                Color32::from_gray(78),
            )
        } else {
            (
                Color32::from_gray(228),
                Color32::from_gray(214),
                Color32::from_gray(200),
            )
        };
        w.inactive.weak_bg_fill = rest;
        w.inactive.bg_stroke = Stroke::NONE;
        w.hovered.weak_bg_fill = hover;
        w.hovered.bg_stroke = Stroke::NONE;
        w.active.weak_bg_fill = press;
        w.active.bg_stroke = Stroke::NONE;
        w.hovered.expansion = 0.0;
        w.active.expansion = 0.0;
    });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_scan();
        if let Some(latest) = self.volumes_rx.try_iter().last() {
            self.volumes = latest;
        }
        if let Phase::Ready(model) = &mut self.phase {
            model.poll_watch();
        }
        let mut open = false;
        let mut rescan = false;

        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.add_space(4.0);
            // Laid out right to left first so a long path can't run under it.
            let row = Vec2::new(ui.available_width(), ui.spacing().interact_size.y);
            let right_first = egui::Layout::right_to_left(egui::Align::Center);
            ui.allocate_ui_with_layout(row, right_first, |ui| {
                self.help |= ui.button(t().help).clicked();
                language_picker(ui);
                if let Some(on) = &mut self.menu_bar {
                    let toggle = ui
                        .toggle_value(on, t().menu_bar)
                        .on_hover_text(t().menu_bar_tip);
                    if toggle.changed()
                        && let Err(e) = menubar::set_enabled(*on)
                    {
                        eprintln!("lightdisks: menu bar item: {e}");
                        *on = menubar::enabled();
                    }
                }
                if let Phase::Ready(model) = &self.phase {
                    ui.separator();
                    rescan = ui
                        .button(t().rescan)
                        .on_hover_text(fill(
                            t().rescan_tip,
                            &[&model.tree.path(model.root).display()],
                        ))
                        .clicked();
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    open = ui.button(t().open).clicked();
                    if let Phase::Ready(model) = &mut self.phase {
                        ui.separator();
                        model.view_controls(ui);
                        ui.separator();
                        model.navigation(ui);
                    }
                });
            });
            ui.add_space(4.0);
        });
        if rescan && let Phase::Ready(model) = std::mem::replace(&mut self.phase, Phase::Picking) {
            self.phase = start_rescan(ui.ctx(), model);
        }

        if let Phase::Ready(model) = &mut self.phase {
            egui::Panel::bottom("status").show(ui, |ui| model.status(ui, &self.volumes));
            egui::Panel::right("legend")
                .resizable(false)
                .show(ui, |ui| {
                    // Laid out first so the list's scroll area can't push it off.
                    if !model.hidden.ids().is_empty() {
                        egui::Panel::bottom("hidden")
                            .resizable(false)
                            .show(ui, |ui| model.hidden_list(ui));
                    }
                    match model.view {
                        View::Folders { .. } => model.folder_list(ui),
                        View::FileTypes => model.legend(ui),
                    }
                });
        }

        let mut scan_disk = None;
        let mut cancel = false;
        egui::CentralPanel::default().show(ui, |ui| match &mut self.phase {
            Phase::Picking => {
                (scan_disk, open) = start_screen(ui, &self.volumes, None, open);
            }
            Phase::Scanning {
                root,
                progress,
                started,
                ..
            } => {
                cancel = scanning(ui, root, progress, *started);
            }
            Phase::Ready(model) => model.treemap(ui),
            Phase::Failed(error) => {
                (scan_disk, open) = start_screen(ui, &self.volumes, Some(error), open);
            }
        });
        if cancel {
            self.end_scan(Target::cancel);
        }
        if let Some(path) = scan_disk {
            self.phase = start_scan(ui.ctx(), path);
        }

        if let Phase::Ready(model) = &mut self.phase {
            model.trash_dialog(ui.ctx());
        }
        if self.help {
            self.help = help_window(ui.ctx());
        }

        if open && let Some(path) = pick_folder() {
            self.phase = start_scan(ui.ctx(), path);
        }
    }
}

/// How to use the app, by topic. Returns false once closed.
fn help_window(ctx: &egui::Context) -> bool {
    let t = t();
    let sections = [
        (t.help_start_title, t.help_start),
        (t.help_views_title, t.help_views),
        (t.help_dims_title, t.help_dims),
        (t.help_age_title, t.help_age),
        (t.help_moving_title, t.help_moving),
        (t.help_camera_title, t.help_camera),
        (t.help_hide_title, t.help_hide),
        (t.help_trash_title, t.help_trash),
        (t.help_rescan_title, t.help_rescan),
        (t.help_lightphotos_title, t.help_lightphotos),
        (t.help_status_title, t.help_status),
        (t.help_menu_bar_title, t.help_menu_bar),
    ];
    let mut close = false;
    let modal = Modal::new(Id::new("help")).show(ctx, |ui| {
        ui.set_max_width(520.0);
        ui.heading(t.help_title);
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .max_height(ctx.content_rect().height() * 0.7)
            .show(ui, |ui| {
                for (heading, body) in sections {
                    ui.add_space(8.0);
                    ui.label(RichText::new(heading).strong());
                    ui.add(Label::new(body).wrap());
                }
            });
        ui.add_space(12.0);
        close = ui.button(t.close).clicked();
    });
    !(close || modal.should_close())
}

/// Three ways in: the home folder, the startup disk, and every mounted
/// volume, each card a Scan button, with a folder picker below. Returns the
/// folder to scan, if a card was clicked, and whether to open the picker.
fn start_screen(
    ui: &mut egui::Ui,
    disks: &[Volume],
    error: Option<&str>,
    open: bool,
) -> (Option<PathBuf>, bool) {
    let mut scan = None;
    let mut open = open;
    let startup = disks.iter().find(|d| d.path == std::path::Path::new("/"));
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() / 8.0).max(24.0));
            if let Some(error) = error {
                ui.label(RichText::new(fill(t().scan_failed, &[&error])).color(Color32::LIGHT_RED));
                ui.add_space(12.0);
            }

            if let Some(home) = std::env::home_dir() {
                section(ui, t().home_section);
                let path = home.display().to_string();
                if scan_card(ui, t().home, &path, |_| {}) {
                    scan = Some(home);
                }
            }

            section(ui, t().main_disk_section);
            let name = startup.map_or("/", |d| d.name.as_str());
            if scan_card(ui, name, "/", |ui| match startup {
                Some(disk) => disk_usage(ui, disk),
                None => {
                    ui.label(RichText::new(t().reading_disk).weak());
                }
            }) {
                scan = Some(PathBuf::from("/"));
            }

            section(ui, t().volumes_section);
            // The startup disk already has its own card above.
            let others: Vec<&Volume> = disks.iter().filter(|d| Some(*d) != startup).collect();
            for disk in &others {
                let name = match disk.removable {
                    true => format!("{}  ⏏", disk.name),
                    false => disk.name.clone(),
                };
                let path = disk.path.display().to_string();
                if scan_card(ui, &name, &path, |ui| disk_usage(ui, disk)) {
                    scan = Some(disk.path.clone());
                }
                ui.add_space(8.0);
            }
            if disks.is_empty() {
                ui.label(RichText::new(t().reading_disks).weak());
            } else if others.is_empty() {
                ui.label(RichText::new(t().no_other_volumes).weak());
            }

            ui.add_space(16.0);
            open |= ui.button(t().choose_folder).clicked();
            ui.add_space(24.0);
        });
    });
    (scan, open)
}

/// A start-screen heading, left-aligned over the cards below it.
fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(14.0);
    ui.allocate_ui_with_layout(
        Vec2::new(CARD_W, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(CARD_W);
            ui.label(RichText::new(title).strong().size(13.0).weak());
        },
    );
    ui.add_space(6.0);
}

/// Width of a card on the start screen.
const CARD_W: f32 = 420.0;

/// A card with `name` and a dimmed `detail` on its first line, "Scan" at its
/// right, and whatever `body` adds below. The whole card is the Scan button;
/// returns true when it is clicked.
fn scan_card(
    ui: &mut egui::Ui,
    name: &str,
    detail: &str,
    body: impl FnOnce(&mut egui::Ui),
) -> bool {
    let mut clicked = false;
    // A fixed-size allocation is centered by the enclosing centered layout,
    // and its left-to-right content stays aligned inside it.
    ui.allocate_ui_with_layout(
        Vec2::new(CARD_W, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            let mut card = egui::Frame::group(ui.style())
                .inner_margin(14.0)
                .corner_radius(10.0)
                .begin(ui);
            {
                let ui = &mut card.content_ui;
                // Labels that select text would take the card's clicks.
                ui.style_mut().interaction.selectable_labels = false;
                ui.set_width(CARD_W - 30.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name).strong().size(16.0));
                    if detail != name {
                        ui.label(RichText::new(detail).weak());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(t().scan)
                                .size(15.0)
                                .color(ui.visuals().hyperlink_color),
                        );
                    });
                });
                body(ui);
            }
            let response = card
                .allocate_space(ui)
                .interact(Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.hovered() {
                let hovered = &ui.visuals().widgets.hovered;
                card.frame.fill = hovered.weak_bg_fill;
                card.frame.stroke = Stroke::new(1.0, ui.visuals().selection.bg_fill);
            }
            card.paint(ui);
            clicked = response.clicked();
        },
    );
    clicked
}

/// A bar of how full `disk` is, and its free space.
fn disk_usage(ui: &mut egui::Ui, disk: &Volume) {
    let used = disk.total.saturating_sub(disk.free) as f32 / disk.total.max(1) as f32;
    let bar = match used {
        u if u >= 0.9 => Color32::from_rgb(0xe0, 0x4f, 0x4f),
        u if u >= 0.8 => Color32::from_rgb(0xe8, 0xa3, 0x3d),
        _ => ui.visuals().selection.bg_fill,
    };
    ui.add(egui::ProgressBar::new(used).desired_height(10.0).fill(bar));
    ui.horizontal(|ui| {
        ui.label(fill(
            t().free_of,
            &[&human_size(disk.free), &human_size(disk.total)],
        ));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(fill(t().percent_used, &[&format!("{:.0}", used * 100.0)])).weak(),
            );
        });
    });
}

/// How long the scanning bar takes to fill most of the way: after this many
/// seconds it is 63% full, after twice as many 86%, and so on, never quite full.
const SCAN_BAR_SECS: f32 = 20.0;

/// Returns true when the user cancels.
fn scanning(
    ui: &mut egui::Ui,
    root: &std::path::Path,
    progress: &Progress,
    started: Instant,
) -> bool {
    let mut cancel = false;
    // The scan's length is unknown, so the bar eases toward full with time.
    let filled = 1.0 - (-started.elapsed().as_secs_f32() / SCAN_BAR_SECS).exp();
    ui.ctx().request_repaint();
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() / 3.0);
        ui.heading(fill(t().scanning, &[&root.display()]));
        ui.add_space(12.0);
        ui.add(
            egui::ProgressBar::new(filled)
                .desired_width(420.0)
                .desired_height(10.0),
        );
        ui.add_space(8.0);
        ui.label(
            RichText::new(match progress.errors {
                0 => fill(
                    t().scan_progress,
                    &[&progress.entries, &human_size(progress.bytes)],
                ),
                n => fill(
                    t().scan_progress_unreadable,
                    &[&progress.entries, &human_size(progress.bytes), &n],
                ),
            })
            .weak(),
        );
        ui.add_space(12.0);
        cancel = ui.button(t().cancel).clicked();
    });
    cancel
}

impl Model {
    fn new(tree: Tree, watch: Result<Watch, String>) -> Self {
        let (watch, notice) = match watch {
            Ok(w) => (Some(w), None),
            Err(e) => (None, Some(e)),
        };
        let disk = volumes::containing(&tree.root_path).map(|v| v.path);
        Model {
            disk,
            lightphotos: photos::find_app(),
            palette: Palette::new(&tree.exts),
            tree,
            root: Tree::ROOT,
            view: View::folders(Tint::Folder),
            used: None,
            selected: None,
            hovered: None,
            confirm_trash: None,
            notice,
            hidden: Hidden::default(),
            revision: 0,
            layout: None,
            camera: Camera::default(),
            transition: None,
            watch,
        }
    }

    /// Applies deletions the watcher has seen on disk.
    fn poll_watch(&mut self) {
        let Some(watch) = &self.watch else {
            return;
        };
        let mut gone = Vec::new();
        loop {
            match watch.rx.try_recv() {
                Ok(WatchMsg::Gone(paths)) => {
                    gone.extend(paths.iter().filter_map(|p| self.tree.lookup(p)));
                }
                Ok(WatchMsg::Overflow) => {
                    self.notice = Some(t().missed_changes.into());
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.watch = None;
                    break;
                }
            }
        }
        if !gone.is_empty() {
            self.forget(&gone);
        }
    }

    /// Drops nodes deleted from disk from the tree and from everything that
    /// points into it.
    fn forget(&mut self, ids: &[NodeId]) {
        for &id in ids {
            self.tree.remove(id);
        }
        self.hidden.sync(&self.tree);
        self.revision += 1;
        let tree = &self.tree;
        let exists = |id: NodeId| tree.ancestors(id).all(|a| tree.node(a).size > 0);
        // A deleted view root gives way to its nearest surviving ancestor.
        self.root = tree
            .ancestors(self.root)
            .find(|&a| exists(a))
            .unwrap_or(Tree::ROOT);
        self.confirm_trash = self.confirm_trash.filter(|&id| exists(id));
        self.hovered = None;
        self.selected = self.selected.and_then(|sel| match sel {
            _ if !exists(sel.node()) => None,
            // A deleted file shrinks its folder's (files) tile.
            Item::Files { dir, .. } => layout::items(tree, &self.hidden, dir)
                .into_iter()
                .find_map(|(item, _)| matches!(item, Item::Files { .. }).then_some(item)),
            Item::Node(_) => Some(sel),
        });
    }

    /// Puts a fresh scan of `dir` in place of the old one, keeping the view
    /// and whatever hidden folders still exist.
    fn graft(&mut self, dir: NodeId, sub: Tree) {
        let hidden: Vec<PathBuf> = self
            .hidden
            .ids()
            .iter()
            .map(|&h| self.tree.path(h))
            .collect();
        self.tree.graft(dir, sub);
        self.hidden = Hidden::default();
        for path in hidden {
            if let Some(id) = self.tree.lookup(&path) {
                self.hidden.hide(&self.tree, id);
            }
        }
        self.root = dir;
        self.palette = Palette::new(&self.tree.exts);
        self.selected = None;
        self.hovered = None;
        self.confirm_trash = None;
        self.layout = None;
        self.transition = None;
        self.revision += 1;
    }

    fn view_controls(&mut self, ui: &mut egui::Ui) {
        for (label, tint) in [(t().folders, Tint::Folder), (t().last_used, Tint::Age)] {
            let on = self.view.tint() == Some(tint);
            if ui.selectable_label(on, label).clicked() && !on {
                self.view = match self.view {
                    View::Folders { depth, city, .. } => View::Folders { depth, city, tint },
                    View::FileTypes => View::folders(tint),
                };
            }
        }
        let types = self.view == View::FileTypes;
        if ui.selectable_label(types, t().file_types).clicked() {
            self.view = View::FileTypes;
        }
        if let View::Folders { depth, city, .. } = &mut self.view {
            ui.separator();
            for (label, three_d) in [("2D", false), ("3D", true)] {
                if ui.selectable_label(*city == three_d, label).clicked() && *city != three_d {
                    *city = three_d;
                    *depth = start_depth(three_d);
                    prefs::set_city(three_d);
                }
            }
            ui.add(egui::Slider::new(depth, 1..=MAX_DEPTH).text(t().depth));
            if *city && ui.button(t().reset_view).clicked() {
                self.camera = Camera::default();
            }
        }
    }

    fn item_name(&self, item: Item) -> &str {
        match item {
            Item::Node(id) => &self.tree.node(id).name,
            Item::Files { .. } => t().files_item,
        }
    }

    fn navigation(&mut self, ui: &mut egui::Ui) {
        let parent = self.tree.node(self.root).parent;
        if ui
            .add_enabled(parent.is_some(), egui::Button::new(t().up))
            .clicked()
        {
            self.root = parent.unwrap_or(self.root);
        }
        ui.separator();
        let mut crumbs: Vec<NodeId> = self.tree.ancestors(self.root).collect();
        crumbs.reverse();
        // Scrolled to the end, so the folder in view shows when the path is long.
        egui::ScrollArea::horizontal()
            .stick_to_right(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, &crumb) in crumbs.iter().enumerate() {
                        if i > 0 {
                            ui.label("›");
                        }
                        if ui
                            .selectable_label(crumb == self.root, &*self.tree.node(crumb).name)
                            .clicked()
                        {
                            self.root = crumb;
                        }
                    }
                });
            });
    }

    fn status(&self, ui: &mut egui::Ui, volumes: &[Volume]) {
        // Laid out right to left first so the truncating path can't push it off.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let disk = self
                .disk
                .as_ref()
                .and_then(|d| volumes.iter().find(|v| &v.path == d));
            if let Some(disk) = disk {
                ui.label(fill(t().disk_free, &[&disk.name, &human_size(disk.free)]));
                ui.separator();
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                self.status_left(ui)
            });
        });
    }

    fn status_left(&self, ui: &mut egui::Ui) {
        {
            if let Some(notice) = &self.notice {
                ui.label(RichText::new(notice).color(Color32::LIGHT_RED));
                ui.separator();
            }
            if self.tree.errors > 0 {
                ui.label(fill(t().unreadable, &[&self.tree.errors]));
                ui.separator();
            }
            match self.hovered.or(self.selected) {
                Some(item) => {
                    let bytes = item.bytes(&self.tree, &self.hidden);
                    ui.label(RichText::new(human_size(bytes)).strong());
                    let root_bytes = self.hidden.size(&self.tree, self.root);
                    if root_bytes > 0 && self.tree.is_within(item.node(), self.root) {
                        ui.label(format!("{:.1}%", 100.0 * bytes as f64 / root_bytes as f64));
                    }
                    if let Some(used) = self.item_used(item) {
                        let days = (unix_now() - used) as f32 / 86_400.0;
                        ui.label(fill(t().last_used_ago, &[&age_text(days)]));
                    }
                    let mut path = self.tree.path(item.node()).display().to_string();
                    if let Item::Files { .. } = item {
                        path.push_str("  ");
                        path.push_str(t().files_item);
                    }
                    ui.add(Label::new(path).truncate());
                }
                None => {
                    ui.label(fill(
                        t().total,
                        &[&human_size(self.hidden.size(&self.tree, self.root))],
                    ));
                }
            }
        }
    }

    fn legend(&self, ui: &mut egui::Ui) {
        ui.heading(t().file_types);
        ui.add_space(4.0);
        let exts = &self.tree.exts;
        let mut shown = 0;
        egui::Grid::new("legend")
            .num_columns(3)
            .striped(true)
            .show(ui, |ui| {
                for &ext in &self.palette.ranked {
                    let bytes = exts.bytes[ext.0 as usize];
                    shown += bytes;
                    let name = match exts.name(ext) {
                        "" => t().no_extension.to_string(),
                        name => format!(".{name}"),
                    };
                    legend_row(ui, self.palette.ext(ext), &name, bytes);
                }
                let total: u64 = exts.bytes.iter().sum();
                legend_row(ui, OTHER, t().other, total - shown);
            });
    }

    fn folder_list(&mut self, ui: &mut egui::Ui) {
        ui.heading(&*self.tree.node(self.root).name);
        ui.add_space(4.0);
        self.refresh_used();
        match self.view {
            View::Folders {
                tint: Tint::Age, ..
            } => age_legend(ui),
            View::Folders { city: true, .. } => district_legend(ui),
            _ => {}
        }
        let hues = top_hues(&self.tree, &self.hidden, self.root);
        let now = unix_now();
        let root_bytes = self.hidden.size(&self.tree, self.root).max(1);
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("folders")
                .num_columns(4)
                .striped(true)
                .show(ui, |ui| {
                    for (item, bytes) in layout::items(&self.tree, &self.hidden, self.root) {
                        let fill = match (self.item_used(item), item) {
                            (Some(used), _) => color::folder_fill(Age::of(used, now).color(), 1),
                            (None, Item::Node(id)) => color::folder_fill(hues[&id], 1),
                            (None, Item::Files { .. }) => color::files_fill(None, 1),
                        };
                        swatch(ui, fill);
                        let name = self.item_name(item);
                        let row = ui
                            .selectable_label(self.selected == Some(item), shorten(name))
                            .on_hover_text(name);
                        if row.clicked() {
                            self.selected = Some(item);
                        }
                        ui.label(human_size(bytes));
                        ui.label(format!("{:.1}%", 100.0 * bytes as f64 / root_bytes as f64));
                        ui.end_row();
                    }
                });
        });
    }

    fn hidden_list(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.heading(t().hidden);
        ui.add_space(4.0);
        let mut restore = Vec::new();
        egui::ScrollArea::vertical()
            .max_height(160.0)
            .show(ui, |ui| {
                egui::Grid::new("hidden")
                    .num_columns(3)
                    .striped(true)
                    .show(ui, |ui| {
                        for &id in self.hidden.ids() {
                            let node = self.tree.node(id);
                            ui.label(shorten(&node.name))
                                .on_hover_text(self.tree.path(id).display().to_string());
                            ui.label(human_size(node.size));
                            if ui.button(t().restore).clicked() {
                                restore.push(id);
                            }
                            ui.end_row();
                        }
                    });
            });
        if self.hidden.ids().len() >= 2 && ui.button(t().restore_all).clicked() {
            restore = self.hidden.ids().to_vec();
        }
        if !restore.is_empty() {
            for id in restore {
                self.hidden.restore(&self.tree, id);
            }
            self.revision += 1;
        }
    }

    /// Brings `used` up to date when the view needs it.
    fn refresh_used(&mut self) {
        let stale = self
            .used
            .as_ref()
            .is_none_or(|(rev, _)| *rev != self.revision);
        if self.view.tint() == Some(Tint::Age) && stale {
            self.used = Some((self.revision, age::last_used(&self.tree, &self.hidden)));
        }
    }

    /// When `item` was last used, if the Last used view is showing.
    fn item_used(&self, item: Item) -> Option<i64> {
        let (_, used) = self
            .used
            .as_ref()
            .filter(|_| self.view.tint() == Some(Tint::Age))?;
        Some(age::of_item(&self.tree, used, item))
    }

    fn treemap(&mut self, ui: &mut egui::Ui) {
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let ppp = ui.ctx().pixels_per_point();
        let size_px = [
            (area.width() * ppp).round() as usize,
            (area.height() * ppp).round() as usize,
        ];
        if size_px[0] == 0 || size_px[1] == 0 {
            return;
        }
        let key = LayoutKey {
            root: self.root,
            size_px,
            revision: self.revision,
            view: self.view,
        };
        let now = ui.input(|i| i.time);
        self.refresh_used();
        if self.layout.as_ref().is_none_or(|l| l.key != key) {
            let fresh = self.build_layout(ui.ctx(), key, area.size());
            if let Some(old) = &self.layout
                && old.key.root != key.root
            {
                self.transition = self.morph(old, &fresh).map(|morph| Transition {
                    morph,
                    start: now,
                    pan_from: self.camera.pan,
                });
                if self.transition.is_none() {
                    self.camera.pan = [0.0, 0.0];
                }
            }
            self.layout = Some(fresh);
        }
        let progress = self.transition.as_ref().map(|tr| {
            let t = city::ease(((now - tr.start) / ZOOM_SECS) as f32);
            self.camera.pan = tr.pan_from.map(|p| p * (1.0 - t));
            t
        });
        if progress.is_some_and(|t| t >= 1.0) {
            self.transition = None;
        }
        if matches!(self.view, View::Folders { city: true, .. }) {
            self.steer(ui, &response, area);
        }
        let cache = self.layout.as_ref().unwrap();

        let painter = ui.painter_at(area);
        let pointer = response.hover_pos();
        let (hovered, hovered_rect, selected_rect) = match &cache.drawn {
            Drawn::Folders { tiles, fills } => {
                let to_screen = |r: Rect| {
                    ERect::from_min_size(area.min + Vec2::new(r.x, r.y), Vec2::new(r.w, r.h))
                };
                for (tile, &fill) in tiles.iter().zip(fills) {
                    let name = self.item_name(tile.item);
                    paint_folder(
                        &painter,
                        tile,
                        to_screen,
                        fill,
                        name,
                        tile.item.bytes(&self.tree, &self.hidden),
                    );
                }
                let hovered = pointer.and_then(|p| {
                    tiles
                        .iter()
                        .rfind(|t| to_screen(t.rect).contains(p))
                        .map(|t| (t.item, to_screen(t.rect)))
                });
                let selected = self
                    .selected
                    .and_then(|s| tiles.iter().find(|t| t.item == s))
                    .map(|t| to_screen(t.rect));
                (hovered.map(|h| h.0), hovered.map(|h| h.1), selected)
            }
            Drawn::FileTypes {
                tiles,
                raster,
                texture,
            } => {
                painter.image(
                    texture.id(),
                    area,
                    ERect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
                let to_screen = |r: Rect| {
                    ERect::from_min_size(
                        area.min + Vec2::new(r.x, r.y) / ppp,
                        Vec2::new(r.w, r.h) / ppp,
                    )
                };
                // The view root shows through only where its children were too
                // small to draw; it is not a selectable item.
                let hovered = pointer
                    .and_then(|pos| {
                        let px = (pos - area.min) * ppp;
                        raster.tile_at(px.x as usize, px.y as usize)
                    })
                    .map(|i| &tiles[i])
                    .filter(|t| t.id != self.root)
                    .map(|t| (Item::Node(t.id), to_screen(t.rect)));
                let selected = match self.selected {
                    Some(Item::Node(id)) => tiles.iter().find(|t| t.id == id),
                    _ => None,
                }
                .map(|t| to_screen(t.rect));
                (hovered.map(|h| h.0), hovered.map(|h| h.1), selected)
            }
            Drawn::City {
                blocks,
                parts,
                roofs,
                scene,
                world,
            } => {
                let projection = Projection::new(
                    &self.camera,
                    *world,
                    [area.min.x, area.min.y, area.width(), area.height()],
                );
                let moving = self.transition.as_ref().zip(progress).map(|(tr, t)| {
                    let (blocks, parts) = tr.morph.at(t);
                    let scene = Arc::new(Scene::new(
                        &blocks,
                        &parts,
                        *world,
                        scene.streets.clone(),
                        false,
                    ));
                    (roofs_of(&blocks, &parts), blocks, parts, scene)
                });
                let (blocks, parts, roofs, scene) = match &moving {
                    Some((roofs, blocks, parts, scene)) => (blocks, parts, roofs, scene),
                    None => (blocks, parts, roofs, scene),
                };
                if moving.is_some() {
                    ui.ctx().request_repaint();
                }
                let hovered = pointer.filter(|_| moving.is_none()).and_then(|p| {
                    let (origin, dir) = projection.ray([p.x, p.y]);
                    city::pick(parts, origin, dir).map(|(block, _)| block)
                });
                let selected = self
                    .selected
                    .and_then(|s| blocks.iter().position(|b| b.item == s));
                // Sized the way egui rounds the callback's viewport.
                let px = |a: f32, b: f32| ((b * ppp).round() - (a * ppp).round()) as u32;
                let size = [px(area.min.x, area.max.x), px(area.min.y, area.max.y)];
                painter.add(egui_wgpu::Callback::new_paint_callback(
                    area,
                    render3d::frame(scene, &projection, *world, hovered, selected, size),
                ));
                roof_signs(&painter, &self.tree, blocks, parts, roofs, &projection);
                if let (Some(i), Some(p)) = (hovered, pointer) {
                    let b = &blocks[i];
                    let label = fill(
                        t().building,
                        &[
                            &self.item_name(b.item),
                            &district_name(b.district),
                            &human_size(b.item.bytes(&self.tree, &self.hidden)),
                            &b.files,
                            &age_text(b.age_days),
                        ],
                    );
                    hover_label(&painter, p, label);
                }
                (hovered.map(|i| blocks[i].item), None, None)
            }
        };
        self.hovered = hovered;

        if let Some(rect) = selected_rect {
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(2.0, Color32::YELLOW),
                StrokeKind::Inside,
            );
        }
        if let Some(rect) = hovered_rect {
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.5, Color32::WHITE),
                StrokeKind::Inside,
            );
        }

        if response.clicked() || response.secondary_clicked() {
            self.selected = self.hovered;
        }
        if response.double_clicked()
            && let Some(item) = self.hovered
        {
            if let Item::Files { .. } = item
                && let Some(dir) = self.photo_folder(item)
            {
                self.open_in_lightphotos(dir);
            } else if let Some(dir) = self.zoom_target(item) {
                self.root = dir;
            }
        }

        response.context_menu(|ui| {
            let Some(item) = self.selected else {
                ui.close();
                return;
            };
            ui.label(RichText::new(self.item_name(item)).strong());
            ui.separator();
            if let Some(dir) = self.photo_folder(item)
                && ui.button(t().open_in_lightphotos).clicked()
            {
                self.open_in_lightphotos(dir);
                ui.close();
            }
            if ui.button(t().reveal_in_finder).clicked() {
                if let Err(e) = Command::new("open")
                    .arg("-R")
                    .arg(self.tree.path(item.node()))
                    .spawn()
                {
                    self.notice = Some(fill(t().finder_failed, &[&e]));
                }
                ui.close();
            }
            let hide = ui.add_enabled(
                matches!(item, Item::Node(id) if self.tree.is_dir(id)),
                egui::Button::new(t().hide),
            );
            if hide.clicked() {
                let id = item.node();
                self.hidden.hide(&self.tree, id);
                self.revision += 1;
                let shown = |i: Option<Item>| i.filter(|i| !self.tree.is_within(i.node(), id));
                self.selected = shown(self.selected);
                self.hovered = shown(self.hovered);
                ui.close();
            }
            let trash = ui.add_enabled(
                matches!(item, Item::Node(_)),
                egui::Button::new(t().move_to_trash_menu),
            );
            if trash.clicked() {
                self.confirm_trash = Some(item.node());
                ui.close();
            }
        });
    }

    /// The move from `old`'s city to `new`'s, when both are cities of the same
    /// size and only the view root changed.
    fn morph(&self, old: &LayoutCache, new: &LayoutCache) -> Option<Morph> {
        let (
            Drawn::City {
                blocks: old_blocks,
                parts: old_parts,
                ..
            },
            Drawn::City {
                blocks,
                parts,
                world,
                ..
            },
        ) = (&old.drawn, &new.drawn)
        else {
            return None;
        };
        let same = LayoutKey {
            root: new.key.root,
            ..old.key
        };
        (same == new.key).then(|| {
            Morph::new(
                &self.tree,
                *world,
                (old.key.root, old_blocks, old_parts),
                (new.key.root, blocks, parts),
            )
        })
    }

    /// The folder `item` stands for in the folder view, when most of the files
    /// directly in it are images and LightPhotos is installed to show them.
    fn photo_folder(&self, item: Item) -> Option<NodeId> {
        self.lightphotos.as_ref()?;
        let dir = match (self.view, item) {
            (View::Folders { .. }, Item::Node(id)) if self.tree.is_dir(id) => id,
            (View::Folders { .. }, Item::Files { dir, .. }) => dir,
            _ => return None,
        };
        photos::mostly_images(&self.tree, dir).then_some(dir)
    }

    fn open_in_lightphotos(&mut self, dir: NodeId) {
        let Some(app) = &self.lightphotos else { return };
        if let Err(e) = photos::open(app, &self.tree.path(dir)) {
            self.notice = Some(fill(t().lightphotos_failed, &[&e]));
        }
    }

    fn zoom_target(&self, item: Item) -> Option<NodeId> {
        let Item::Node(id) = item else {
            return None;
        };
        let target = match self.view {
            View::Folders { .. } => id,
            View::FileTypes => self.tree.child_toward(self.root, id)?,
        };
        self.tree.is_dir(target).then_some(target)
    }

    /// Orbits on drag, pans on shift- or middle-drag, and zooms on scroll or
    /// pinch.
    fn steer(&mut self, ui: &egui::Ui, response: &egui::Response, area: ERect) {
        let cam = &mut self.camera;
        let delta = response.drag_delta();
        let shift = ui.input(|i| i.modifiers.shift);
        let panning = response.dragged_by(PointerButton::Middle)
            || (shift && response.dragged_by(PointerButton::Primary));
        if panning {
            let scale = area.width().max(area.height());
            let k = 1.6 * scale / (cam.zoom * area.height());
            let (sy, cy) = cam.yaw.sin_cos();
            let right = [sy, -cy];
            let forward = [-cy, -sy];
            for a in 0..2 {
                cam.pan[a] += (-right[a] * delta.x + forward[a] * delta.y) * k;
            }
        } else if response.dragged_by(PointerButton::Primary) {
            cam.yaw += delta.x * 0.008;
            cam.pitch = (cam.pitch + delta.y * 0.006).clamp(city::MIN_PITCH, city::MAX_PITCH);
        }
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            cam.zoom = (cam.zoom * (scroll * 0.003).exp() * pinch).clamp(0.4, 12.0);
        }
    }

    fn build_layout(&self, ctx: &egui::Context, key: LayoutKey, points: Vec2) -> LayoutCache {
        let drawn = match key.view {
            View::Folders { depth, city, tint } => {
                let rect = Rect {
                    x: 0.0,
                    y: 0.0,
                    w: points.x,
                    h: points.y,
                };
                let tiles = layout::folders(
                    &self.tree,
                    &self.hidden,
                    key.root,
                    rect,
                    depth,
                    MIN_FOLDER_PT,
                );
                let fills = match (tint, &self.used) {
                    (Tint::Age, Some((_, used))) => age_fills(&self.tree, used, &tiles),
                    _ => folder_fills(&self.tree, &self.hidden, key.root, &tiles),
                };
                if city {
                    let stats = city::stats(&self.tree, &self.hidden);
                    let scale = rect.w.max(rect.h);
                    let now = unix_now();
                    let blocks = city::build(&self.tree, &stats, &tiles, &fills, scale, now);
                    let parts = city::massing(&blocks, scale);
                    let streets = Arc::new(StreetMap::new(&blocks, rect, city::STREET_TEXELS));
                    Drawn::City {
                        roofs: roofs_of(&blocks, &parts),
                        scene: Arc::new(Scene::new(&blocks, &parts, rect, streets, true)),
                        blocks,
                        parts,
                        world: rect,
                    }
                } else {
                    Drawn::Folders { tiles, fills }
                }
            }
            View::FileTypes => {
                let [w, h] = key.size_px;
                let rect = Rect {
                    x: 0.0,
                    y: 0.0,
                    w: w as f32,
                    h: h as f32,
                };
                let tiles = layout::layout(&self.tree, &self.hidden, key.root, rect, MIN_TILE_PX);
                let mut raster =
                    render::rasterize(&tiles, w, h, |t| self.palette.node(self.tree.node(t.id)));
                let image =
                    ColorImage::from_rgba_unmultiplied([w, h], &std::mem::take(&mut raster.rgba));
                let texture = ctx.load_texture("treemap", image, TextureOptions::NEAREST);
                Drawn::FileTypes {
                    tiles,
                    raster,
                    texture,
                }
            }
        };
        LayoutCache { key, drawn }
    }

    fn trash_dialog(&mut self, ctx: &egui::Context) {
        let Some(target) = self.confirm_trash else {
            return;
        };
        let path = self.tree.path(target);
        let mut confirmed = false;
        let mut cancelled = false;
        let modal = Modal::new(Id::new("confirm-trash")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading(t().trash_title);
            ui.add(Label::new(path.display().to_string()).wrap());
            ui.label(fill(
                t().trash_body,
                &[&human_size(self.tree.node(target).size)],
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                confirmed = ui.button(t().move_to_trash).clicked();
                cancelled = ui.button(t().cancel).clicked();
            });
        });
        if cancelled || modal.should_close() {
            self.confirm_trash = None;
        }
        if !confirmed {
            return;
        }
        self.confirm_trash = None;
        match trash::delete(&path) {
            Ok(()) => {
                self.forget(&[target]);
                self.notice = None;
            }
            Err(e) => self.notice = Some(fill(t().trash_failed, &[&e])),
        }
    }
}

/// One hue per folder in the view root, by size rank.
fn top_hues(tree: &Tree, hidden: &Hidden, root: NodeId) -> HashMap<NodeId, Rgb> {
    layout::items(tree, hidden, root)
        .into_iter()
        .filter_map(|(item, _)| match item {
            Item::Node(id) => Some(id),
            Item::Files { .. } => None,
        })
        .enumerate()
        .map(|(rank, id)| (id, color::folder_hue(rank)))
        .collect()
}

/// Each tile takes the hue of its top-level ancestor, which in pre-order is
/// the latest depth-1 tile.
fn folder_fills(tree: &Tree, hidden: &Hidden, root: NodeId, tiles: &[FolderTile]) -> Vec<Rgb> {
    let hues = top_hues(tree, hidden, root);
    let mut hue = None;
    tiles
        .iter()
        .map(|t| {
            if t.depth == 1 {
                hue = match t.item {
                    Item::Node(id) => Some(hues[&id]),
                    Item::Files { .. } => None,
                };
            }
            match t.item {
                Item::Node(_) => color::folder_fill(hue.unwrap_or(OTHER), t.depth),
                Item::Files { .. } => color::files_fill(hue, t.depth),
            }
        })
        .collect()
}

/// Each tile colored by how long since anything in it was used, lighter at
/// each depth like `folder_fills`.
fn age_fills(tree: &Tree, used: &[i64], tiles: &[FolderTile]) -> Vec<Rgb> {
    let now = unix_now();
    tiles
        .iter()
        .map(|t| {
            let hue = Age::of(age::of_item(tree, used, t.item), now).color();
            color::folder_fill(hue, t.depth)
        })
        .collect()
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn paint_folder(
    painter: &Painter,
    tile: &FolderTile,
    to_screen: impl Fn(Rect) -> ERect,
    fill: Rgb,
    name: &str,
    bytes: u64,
) {
    let rect = to_screen(tile.rect);
    painter.rect_filled(rect, 0.0, rgb(fill));
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, Color32::from_black_alpha(160)),
        StrokeKind::Inside,
    );
    let ink = rgb(color::ink(fill));
    let size = human_size(bytes);
    if let Some(header) = tile.header {
        let header = to_screen(header).shrink2(Vec2::new(4.0, 0.0));
        painter
            .with_clip_rect(header.intersect(painter.clip_rect()))
            .text(
                header.left_center(),
                Align2::LEFT_CENTER,
                format!("{name}  {size}"),
                LABEL_FONT,
                ink,
            );
        return;
    }
    let room = rect.shrink(3.0);
    let name = painter.layout_no_wrap(name.to_owned(), LABEL_FONT, ink);
    if name.size().x > room.width() || name.size().y > room.height() {
        return;
    }
    let size = painter.layout_no_wrap(size, LABEL_FONT, ink);
    let both = size.size().x <= room.width() && name.size().y + size.size().y <= room.height();
    let lines = if both { vec![name, size] } else { vec![name] };
    let mut y = room.center().y - lines.iter().map(|g| g.size().y).sum::<f32>() / 2.0;
    for galley in lines {
        let pos = Pos2::new(room.center().x - galley.size().x / 2.0, y);
        y += galley.size().y;
        painter.galley(pos, galley, ink);
    }
}

fn rgb(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn swatch(ui: &mut egui::Ui, color: Rgb) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
    ui.painter().rect_filled(rect, 2.0, rgb(color));
}

fn legend_row(ui: &mut egui::Ui, color: Rgb, name: &str, bytes: u64) {
    swatch(ui, color);
    ui.label(name);
    ui.label(human_size(bytes));
    ui.end_row();
}

fn shorten(name: &str) -> String {
    if name.chars().count() > 28 {
        name.chars().take(27).chain(['…']).collect()
    } else {
        name.into()
    }
}

/// Names the folders whose roofs face the camera unhidden and are big enough
/// on screen to letter, flat across their top tier.
fn roof_signs(
    painter: &Painter,
    tree: &Tree,
    blocks: &[Block],
    parts: &[Part],
    roofs: &[Option<usize>],
    projection: &Projection,
) {
    let mut mesh = Mesh::default();
    let eye = projection.eye;
    for (i, b) in blocks.iter().enumerate() {
        let (city::Shape::Tower, Item::Node(id), Some(k)) = (b.shape, b.item, roofs[i]) else {
            continue;
        };
        let p = &parts[k];
        let z = p.top();
        if eye[2] <= z {
            continue;
        }
        let [x, y, _] = p.min;
        let (x1, y1) = (x + p.size[0], y + p.size[1]);
        let corners = [[x, y, z], [x1, y, z], [x1, y1, z], [x, y1, z]];
        let Some(q) = project_quad(projection, &corners) else {
            continue;
        };
        if q[0].distance(q[2]).max(q[1].distance(q[3])) < SIGN_MIN_ROOF_PX {
            continue;
        }
        let center = [(x + x1) / 2.0, (y + y1) / 2.0, z];
        let to = city::sub(center, eye);
        let dist = city::dot(to, to).sqrt();
        let hidden = city::pick(parts, eye, city::scale_v(to, 1.0 / dist))
            .is_some_and(|(hit, t)| hit != i && t < dist * 0.995);
        if !hidden {
            roof_sign(
                &mut mesh,
                painter,
                projection,
                &corners,
                &tree.node(id).name,
            );
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// For each block, the part whose top is its roof: the highest tier of its
/// body.
fn roofs_of(blocks: &[Block], parts: &[Part]) -> Vec<Option<usize>> {
    let mut roofs: Vec<Option<usize>> = vec![None; blocks.len()];
    for (k, p) in parts.iter().enumerate() {
        if matches!(p.material, city::Material::Facade(_))
            && roofs[p.block].is_none_or(|r| parts[r].top() < p.top())
        {
            roofs[p.block] = Some(k);
        }
    }
    roofs
}

/// Roofs smaller than this across on screen go unlettered without testing
/// whether they show.
const SIGN_MIN_ROOF_PX: f32 = 30.0;

/// Text taller than this many points on screen is laid out afresh at a bigger
/// size, so glyphs stay sharp up close; shorter than the minimum is skipped.
const SIGN_MIN_PT: f32 = 6.0;
const SIGN_MAX_PT: f32 = 64.0;
const SIGN_PROBE_PT: f32 = 16.0;

/// Paints `name` flat across a roof as though lettered on it, turned whichever
/// way round reads most nearly left to right on screen. `roof` runs round the
/// top face from its low x, low y corner.
fn roof_sign(
    mesh: &mut Mesh,
    painter: &Painter,
    projection: &Projection,
    roof: &[city::Vec3; 4],
    name: &str,
) {
    let [x0, y0, z] = roof[0];
    let [x1, y1, _] = roof[2];
    let center = [(x0 + x1) / 2.0, (y0 + y1) / 2.0, z];
    let screen = |p: city::Vec3| projection.project(p).map(|[x, y]| Pos2::new(x, y));
    let Some(mid) = screen(center) else {
        return;
    };
    // Reading direction and the text's up, both on the ground plane. The
    // world's y axis runs away from the default view, so up is -y there.
    let probe = (x1 - x0).min(y1 - y0) * 0.25;
    let along = |u: [f32; 2]| {
        screen([center[0] + u[0] * probe, center[1] + u[1] * probe, z])
            .map_or(f32::MIN, |p| (p - mid).normalized().x)
    };
    let Some((u, v)) = [
        ([1.0, 0.0], [0.0, -1.0]),
        ([0.0, 1.0], [1.0, 0.0]),
        ([-1.0, 0.0], [0.0, 1.0]),
        ([0.0, -1.0], [-1.0, 0.0]),
    ]
    .into_iter()
    .max_by(|a, b| along(a.0).total_cmp(&along(b.0))) else {
        return;
    };
    let (len_u, len_v) = if u[0] != 0.0 {
        (x1 - x0, y1 - y0)
    } else {
        (y1 - y0, x1 - x0)
    };

    // Galley points to world: centred, scaled to fit the roof with a margin.
    let place = |size: Vec2| {
        let pad = Vec2::new(size.y * 0.35, size.y * 0.1);
        let plate = size + pad * 2.0;
        let k = (0.86 * len_u / plate.x).min(0.6 * len_v / plate.y);
        move |p: Pos2| -> city::Vec3 {
            let (a, b) = ((p.x - size.x / 2.0) * k, (size.y / 2.0 - p.y) * k);
            [
                center[0] + u[0] * a + v[0] * b,
                center[1] + u[1] * a + v[1] * b,
                z,
            ]
        }
    };
    let layout =
        |pt: f32| painter.layout_no_wrap(name.to_owned(), FontId::proportional(pt), Color32::WHITE);
    let probe = layout(SIGN_PROBE_PT);
    let at = place(probe.size());
    let (Some(top), Some(bottom)) = (
        screen(at(Pos2::new(probe.size().x / 2.0, 0.0))),
        screen(at(Pos2::new(probe.size().x / 2.0, probe.size().y))),
    ) else {
        return;
    };
    let on_screen = SIGN_PROBE_PT * top.distance(bottom) / probe.size().y;
    if on_screen < SIGN_MIN_PT {
        return;
    }
    let galley = layout(((on_screen / 4.0).round() * 4.0).clamp(8.0, SIGN_MAX_PT));
    let size = galley.size();
    let at = place(size);

    let pad = Vec2::new(size.y * 0.35, size.y * 0.1);
    let plate = [
        Pos2::ZERO - pad,
        Pos2::new(size.x + pad.x, -pad.y),
        (size + pad).to_pos2(),
        Pos2::new(-pad.x, size.y + pad.y),
    ];
    let Some(plate) = project_quad(projection, &plate.map(at)) else {
        return;
    };
    add_quad(mesh, plate, Color32::from_black_alpha(120));

    let [tw, th] = painter.fonts(|f| f.font_image_size());
    let uv_scale = Vec2::new(1.0 / tw as f32, 1.0 / th as f32);
    for row in &galley.rows {
        let base = mesh.vertices.len() as u32;
        for vertex in &row.visuals.mesh.vertices {
            let Some(pos) = screen(at(row.pos + vertex.pos.to_vec2())) else {
                mesh.vertices.truncate(base as usize);
                return;
            };
            mesh.vertices.push(egui::epaint::Vertex {
                pos,
                uv: (vertex.uv.to_vec2() * uv_scale).to_pos2(),
                color: Color32::from_white_alpha(235),
            });
        }
        mesh.indices
            .extend(row.visuals.mesh.indices.iter().map(|i| i + base));
    }
}

fn project_quad(projection: &Projection, corners: &[city::Vec3; 4]) -> Option<[Pos2; 4]> {
    let mut out = [Pos2::ZERO; 4];
    for (o, &c) in out.iter_mut().zip(corners) {
        let [x, y] = projection.project(c)?;
        *o = Pos2::new(x, y);
    }
    Some(out)
}

fn add_quad(mesh: &mut Mesh, q: [Pos2; 4], color: Color32) {
    let base = mesh.vertices.len() as u32;
    for p in q {
        mesh.colored_vertex(p, color);
    }
    mesh.add_triangle(base, base + 1, base + 2);
    mesh.add_triangle(base, base + 2, base + 3);
}

fn hover_label(painter: &Painter, pointer: Pos2, text: String) {
    let galley = painter.layout_no_wrap(text, LABEL_FONT, Color32::WHITE);
    let pos = pointer + Vec2::new(14.0, 14.0);
    let rect = ERect::from_min_size(pos, galley.size()).expand(4.0);
    painter.rect_filled(rect, 3.0, Color32::from_black_alpha(200));
    painter.galley(pos, galley, Color32::WHITE);
}

fn district_name(d: District) -> &'static str {
    match d {
        District::Office => t().district_office,
        District::Entertainment => t().district_entertainment,
        District::Gallery => t().district_gallery,
        District::Warehouse => t().district_warehouse,
        District::Residential => t().district_residential,
        District::Mixed => t().district_mixed,
    }
}

/// Which building stands for which kind of contents, with the roof note.
fn district_legend(ui: &mut egui::Ui) {
    // Each district's facade, as it reads from afar.
    let rows: [(District, Rgb); 6] = [
        (District::Office, [96, 150, 190]),
        (District::Entertainment, [255, 64, 180]),
        (District::Gallery, [222, 214, 196]),
        (District::Warehouse, [150, 158, 164]),
        (District::Residential, [146, 62, 44]),
        (District::Mixed, [158, 154, 146]),
    ];
    egui::Grid::new("districts").num_columns(2).show(ui, |ui| {
        for (district, color) in rows {
            swatch(ui, color);
            ui.label(district_name(district));
            ui.end_row();
        }
    });
    ui.label(RichText::new(t().district_note).weak());
    ui.separator();
}

/// The age colors, newest first, with the caveat about read times.
fn age_legend(ui: &mut egui::Ui) {
    let t = t();
    let names = [
        t.age_month,
        t.age_half_year,
        t.age_year,
        t.age_two_years,
        t.age_older,
    ];
    egui::Grid::new("ages").num_columns(2).show(ui, |ui| {
        for (age, name) in Age::ALL.into_iter().zip(names) {
            swatch(ui, color::folder_fill(age.color(), 1));
            ui.label(name);
            ui.end_row();
        }
    });
    ui.label(RichText::new(t.age_note).weak());
    ui.separator();
}

fn age_text(days: f32) -> String {
    let ago = |n: f32, one: &str, many: &str| {
        let n = n.floor() as u64;
        fill(if n == 1 { one } else { many }, &[&n])
    };
    let t = t();
    match days {
        d if d < 1.0 => t.today.into(),
        d if d < 60.0 => ago(d, t.day_ago, t.days_ago),
        d if d < 730.0 => ago(d / 30.44, t.month_ago, t.months_ago),
        d => ago(d / 365.25, t.year_ago, t.years_ago),
    }
}
