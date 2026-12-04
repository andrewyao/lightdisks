use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Id, Label, Mesh, Modal, Painter, PointerButton,
    Pos2, Rect as ERect, RichText, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions,
    Vec2,
};
use eframe::egui_wgpu;

use crate::city::{self, Block, Camera, District, Morph, Part, Projection, StreetMap};

use crate::color::{self, OTHER, Palette, Rgb};
use crate::hidden::Hidden;
use crate::human_size;
use crate::layout::{self, FolderTile, Item, Rect, Tile};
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
    },
    FileTypes,
}

pub enum Phase {
    Picking,
    Scanning {
        root: PathBuf,
        rx: Receiver<ScanMsg>,
        progress: Progress,
        /// Started with the scan so deletions during it are not missed.
        watch: Result<Watch, String>,
    },
    Ready(Box<Model>),
    Failed(String),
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
    layout: Option<LayoutCache>,
    camera: Camera,
    transition: Option<Transition>,
    /// Deletions on disk; `None` when watching could not start.
    watch: Option<Watch>,
    /// Where the disk holding the scan is mounted, to find it in `App::volumes`.
    disk: Option<PathBuf>,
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
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, path: Option<PathBuf>) -> Self {
        // Without a folder, the start screen offers the disks and a folder picker.
        let phase = match path {
            Some(path) => start_scan(&cc.egui_ctx, path),
            None => Phase::Picking,
        };
        if let Some(state) = &cc.wgpu_render_state {
            render3d::install(state);
        }
        let ctx = cc.egui_ctx.clone();
        App {
            phase,
            volumes: Vec::new(),
            volumes_rx: volumes::spawn(move || ctx.request_repaint()),
        }
    }

    fn poll_scan(&mut self) {
        let Phase::Scanning {
            rx,
            progress,
            watch,
            ..
        } = &mut self.phase
        else {
            return;
        };
        loop {
            match rx.try_recv() {
                Ok(ScanMsg::Progress(p)) => *progress = p,
                Ok(ScanMsg::Done(tree)) => {
                    let watch = std::mem::replace(watch, Err(String::new()));
                    self.phase = Phase::Ready(Box::new(Model::new(tree, watch)));
                    return;
                }
                Ok(ScanMsg::Failed(e)) => {
                    self.phase = Phase::Failed(e);
                    return;
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.phase = Phase::Failed("the scan stopped unexpectedly".into());
                    return;
                }
            }
        }
    }
}

fn pick_folder() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Choose a folder to scan")
        .pick_folder()
}

fn start_scan(ctx: &egui::Context, root: PathBuf) -> Phase {
    let repaint = ctx.clone();
    let watch = watch::spawn(&root, move || repaint.request_repaint())
        .map_err(|e| format!("Not watching for deletions: {e}"));
    let ctx = ctx.clone();
    let rx = scan::spawn(root.clone(), move || ctx.request_repaint());
    Phase::Scanning {
        root,
        rx,
        progress: Progress::default(),
        watch,
    }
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

        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                open = ui.button("Open…").clicked();
                if let Phase::Ready(model) = &mut self.phase {
                    ui.separator();
                    model.view_controls(ui);
                    ui.separator();
                    model.navigation(ui);
                }
            });
        });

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
        egui::CentralPanel::default().show(ui, |ui| match &mut self.phase {
            Phase::Picking => {
                (scan_disk, open) = start_screen(ui, &self.volumes, None, open);
            }
            Phase::Scanning { root, progress, .. } => {
                if scanning(ui, root, progress) {
                    self.phase = Phase::Picking;
                }
            }
            Phase::Ready(model) => model.treemap(ui),
            Phase::Failed(error) => {
                (scan_disk, open) = start_screen(ui, &self.volumes, Some(error), open);
            }
        });
        if let Some(path) = scan_disk {
            self.phase = start_scan(ui.ctx(), path);
        }

        if let Phase::Ready(model) = &mut self.phase {
            model.trash_dialog(ui.ctx());
        }

        if open && let Some(path) = pick_folder() {
            self.phase = start_scan(ui.ctx(), path);
        }
    }
}

/// The disks with their free space, each with a Scan button, and a folder
/// picker below. Returns the disk to scan, if one was clicked, and whether to
/// open the folder picker.
fn start_screen(
    ui: &mut egui::Ui,
    disks: &[Volume],
    error: Option<&str>,
    open: bool,
) -> (Option<PathBuf>, bool) {
    let mut scan = None;
    let mut open = open;
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() / 4.0);
        if let Some(error) = error {
            ui.label(RichText::new(format!("Scan failed: {error}")).color(Color32::LIGHT_RED));
            ui.add_space(12.0);
        }
        ui.heading("Disks");
        ui.add_space(8.0);
        for disk in disks {
            if disk_card(ui, disk) {
                scan = Some(disk.path.clone());
            }
            ui.add_space(8.0);
        }
        if disks.is_empty() {
            ui.label(RichText::new("Reading disks…").weak());
        }
        ui.add_space(16.0);
        open |= ui.button("Choose a folder to scan…").clicked();
    });
    (scan, open)
}

/// Width of a disk's card on the start screen.
const DISK_CARD_W: f32 = 420.0;

/// One disk as a card: name and Scan button, a bar of how full it is, and
/// its free space. Returns true when Scan is clicked.
fn disk_card(ui: &mut egui::Ui, disk: &Volume) -> bool {
    let used = disk.total.saturating_sub(disk.free) as f32 / disk.total.max(1) as f32;
    let fill = match used {
        u if u >= 0.9 => Color32::from_rgb(0xe0, 0x4f, 0x4f),
        u if u >= 0.8 => Color32::from_rgb(0xe8, 0xa3, 0x3d),
        _ => ui.visuals().selection.bg_fill,
    };
    let mut clicked = false;
    // A fixed-size allocation is centered by the enclosing centered layout,
    // and its left-to-right content stays aligned inside it.
    ui.allocate_ui_with_layout(
        Vec2::new(DISK_CARD_W, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            egui::Frame::group(ui.style())
                .inner_margin(12.0)
                .corner_radius(8.0)
                .show(ui, |ui| {
                    ui.set_width(DISK_CARD_W - 26.0);
                    ui.horizontal(|ui| {
                        let name = match disk.removable {
                            true => format!("{}  ⏏", disk.name),
                            false => disk.name.clone(),
                        };
                        ui.label(RichText::new(name).strong().size(15.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            clicked = ui.button("Scan").clicked();
                        });
                    });
                    ui.add(
                        egui::ProgressBar::new(used)
                            .desired_height(10.0)
                            .fill(fill),
                    );
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "{} free of {}",
                            human_size(disk.free),
                            human_size(disk.total)
                        ));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("{:.0}% used", used * 100.0)).weak());
                        });
                    });
                });
        },
    );
    clicked
}

/// Returns true when the user cancels.
fn scanning(ui: &mut egui::Ui, root: &std::path::Path, progress: &Progress) -> bool {
    let mut cancel = false;
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() / 3.0);
        ui.spinner();
        ui.heading(format!("Scanning {}", root.display()));
        ui.label(format!(
            "{} items, {}{}",
            progress.entries,
            human_size(progress.bytes),
            match progress.errors {
                0 => String::new(),
                n => format!(", {n} unreadable"),
            }
        ));
        ui.add(Label::new(RichText::new(progress.current.display().to_string()).weak()).truncate());
        cancel = ui.button("Cancel").clicked();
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
            palette: Palette::new(&tree.exts),
            tree,
            root: Tree::ROOT,
            view: View::Folders {
                depth: DEFAULT_DEPTH,
                city: false,
            },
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
                    self.notice =
                        Some("Some changes on disk may have been missed; reopen to rescan".into());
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

    fn view_controls(&mut self, ui: &mut egui::Ui) {
        let folders = matches!(self.view, View::Folders { .. });
        if ui.selectable_label(folders, "Folders").clicked() && !folders {
            self.view = View::Folders {
                depth: DEFAULT_DEPTH,
                city: false,
            };
        }
        if ui.selectable_label(!folders, "File types").clicked() {
            self.view = View::FileTypes;
        }
        if let View::Folders { depth, city } = &mut self.view {
            ui.separator();
            if ui.selectable_label(!*city, "2D").clicked() {
                *city = false;
            }
            if ui.selectable_label(*city, "3D").clicked() {
                *city = true;
            }
            ui.add(egui::Slider::new(depth, 1..=MAX_DEPTH).text("depth"));
            if *city && ui.button("Reset view").clicked() {
                self.camera = Camera::default();
            }
        }
    }

    fn item_name(&self, item: Item) -> &str {
        match item {
            Item::Node(id) => &self.tree.node(id).name,
            Item::Files { .. } => "(files)",
        }
    }

    fn navigation(&mut self, ui: &mut egui::Ui) {
        let parent = self.tree.node(self.root).parent;
        if ui
            .add_enabled(parent.is_some(), egui::Button::new("Up"))
            .clicked()
        {
            self.root = parent.unwrap_or(self.root);
        }
        ui.separator();
        let mut crumbs: Vec<NodeId> = self.tree.ancestors(self.root).collect();
        crumbs.reverse();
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
    }

    fn status(&self, ui: &mut egui::Ui, volumes: &[Volume]) {
        // Laid out right to left first so the truncating path can't push it off.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let disk = self
                .disk
                .as_ref()
                .and_then(|d| volumes.iter().find(|v| &v.path == d));
            if let Some(disk) = disk {
                ui.label(format!("{}: {} free", disk.name, human_size(disk.free)));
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
                ui.label(format!("{} unreadable", self.tree.errors));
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
                    let mut path = self.tree.path(item.node()).display().to_string();
                    if let Item::Files { .. } = item {
                        path.push_str("  (files)");
                    }
                    ui.add(Label::new(path).truncate());
                }
                None => {
                    ui.label(format!(
                        "{} total",
                        human_size(self.hidden.size(&self.tree, self.root))
                    ));
                }
            }
        }
    }

    fn legend(&self, ui: &mut egui::Ui) {
        ui.heading("File types");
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
                        "" => "(no extension)".to_string(),
                        name => format!(".{name}"),
                    };
                    legend_row(ui, self.palette.ext(ext), &name, bytes);
                }
                let total: u64 = exts.bytes.iter().sum();
                legend_row(ui, OTHER, "Other", total - shown);
            });
    }

    fn folder_list(&mut self, ui: &mut egui::Ui) {
        ui.heading(&*self.tree.node(self.root).name);
        ui.add_space(4.0);
        if matches!(self.view, View::Folders { city: true, .. }) {
            district_legend(ui);
        }
        let hues = top_hues(&self.tree, &self.hidden, self.root);
        let root_bytes = self.hidden.size(&self.tree, self.root).max(1);
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("folders")
                .num_columns(4)
                .striped(true)
                .show(ui, |ui| {
                    for (item, bytes) in layout::items(&self.tree, &self.hidden, self.root) {
                        let fill = match item {
                            Item::Node(id) => color::folder_fill(hues[&id], 1),
                            Item::Files { .. } => color::files_fill(None, 1),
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
        ui.heading("Hidden");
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
                            if ui.button("Restore").clicked() {
                                restore.push(id);
                            }
                            ui.end_row();
                        }
                    });
            });
        if self.hidden.ids().len() >= 2 && ui.button("Restore all").clicked() {
            restore = self.hidden.ids().to_vec();
        }
        if !restore.is_empty() {
            for id in restore {
                self.hidden.restore(&self.tree, id);
            }
            self.revision += 1;
        }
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
                    let label = format!(
                        "{}\n{}\n{}  ·  {} files\nchanged {}",
                        self.item_name(b.item),
                        district_name(b.district),
                        human_size(b.item.bytes(&self.tree, &self.hidden)),
                        b.files,
                        age_text(b.age_days),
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
            && let Some(dir) = self.hovered.and_then(|item| self.zoom_target(item))
        {
            self.root = dir;
        }

        response.context_menu(|ui| {
            let Some(item) = self.selected else {
                ui.close();
                return;
            };
            ui.label(RichText::new(self.item_name(item)).strong());
            ui.separator();
            if ui.button("Reveal in Finder").clicked() {
                if let Err(e) = Command::new("open")
                    .arg("-R")
                    .arg(self.tree.path(item.node()))
                    .spawn()
                {
                    self.notice = Some(format!("Could not open Finder: {e}"));
                }
                ui.close();
            }
            let hide = ui.add_enabled(
                matches!(item, Item::Node(id) if self.tree.is_dir(id)),
                egui::Button::new("Hide"),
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
                egui::Button::new("Move to Trash…"),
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
            View::Folders { depth, city } => {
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
                let fills = folder_fills(&self.tree, &self.hidden, key.root, &tiles);
                if city {
                    let stats = city::stats(&self.tree, &self.hidden);
                    let scale = rect.w.max(rect.h);
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_secs() as i64);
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
            ui.heading("Move to Trash?");
            ui.add(Label::new(path.display().to_string()).wrap());
            ui.label(format!(
                "{} will be moved to the Trash.",
                human_size(self.tree.node(target).size)
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                confirmed = ui.button("Move to Trash").clicked();
                cancelled = ui.button("Cancel").clicked();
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
            Err(e) => self.notice = Some(format!("Could not move to Trash: {e}")),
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
        District::Office => "Office (programs)",
        District::Entertainment => "Entertainment (video, audio)",
        District::Gallery => "Gallery & park (images)",
        District::Warehouse => "Warehouse (data, archives)",
        District::Residential => "Residential (text, code)",
        District::Mixed => "Mixed use",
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
    ui.label(
        RichText::new(
            "A building takes the kind most of its files are. Older buildings are darker. \
             Roofs are tinted by the folder colors below.",
        )
        .weak(),
    );
    ui.separator();
}

fn age_text(days: f32) -> String {
    let plural = |n: f32, unit: &str| {
        let n = n.floor() as u64;
        format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
    };
    match days {
        d if d < 1.0 => "today".into(),
        d if d < 60.0 => plural(d, "day"),
        d if d < 730.0 => plural(d / 30.44, "month"),
        d => plural(d / 365.25, "year"),
    }
}
