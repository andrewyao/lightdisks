use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Id, Label, Mesh, Modal, Painter, PointerButton,
    Pos2, Rect as ERect, RichText, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions,
    Vec2,
};

use crate::city::{self, Block, Camera, District, Projection};

use crate::color::{self, OTHER, Palette, Rgb};
use crate::hidden::Hidden;
use crate::human_size;
use crate::layout::{self, FolderTile, Item, Rect, Tile};
use crate::render::{self, Raster};
use crate::scan::{self, Progress, ScanMsg};
use crate::tree::{NodeId, Tree};

const MIN_TILE_PX: f32 = 2.0;
const MIN_FOLDER_PT: f32 = 3.0;
const MAX_DEPTH: u8 = 4;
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
        world: Rect,
    },
}

pub struct App {
    phase: Phase,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, path: Option<PathBuf>) -> Self {
        let phase = match path.or_else(pick_folder) {
            Some(path) => start_scan(&cc.egui_ctx, path),
            None => Phase::Picking,
        };
        App { phase }
    }

    fn poll_scan(&mut self) {
        let Phase::Scanning { rx, progress, .. } = &mut self.phase else {
            return;
        };
        loop {
            match rx.try_recv() {
                Ok(ScanMsg::Progress(p)) => *progress = p,
                Ok(ScanMsg::Done(tree)) => {
                    self.phase = Phase::Ready(Box::new(Model::new(tree)));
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
    let ctx = ctx.clone();
    let rx = scan::spawn(root.clone(), move || ctx.request_repaint());
    Phase::Scanning {
        root,
        rx,
        progress: Progress::default(),
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_scan();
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
            egui::Panel::bottom("status").show(ui, |ui| model.status(ui));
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

        egui::CentralPanel::default().show(ui, |ui| match &mut self.phase {
            Phase::Picking => {
                ui.centered_and_justified(|ui| {
                    open |= ui.button("Choose a folder to scan…").clicked();
                });
            }
            Phase::Scanning { root, progress, .. } => {
                if scanning(ui, root, progress) {
                    self.phase = Phase::Picking;
                }
            }
            Phase::Ready(model) => model.treemap(ui),
            Phase::Failed(error) => {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new(format!("Scan failed: {error}")).color(Color32::LIGHT_RED),
                    );
                });
            }
        });

        if let Phase::Ready(model) = &mut self.phase {
            model.trash_dialog(ui.ctx());
        }

        if open && let Some(path) = pick_folder() {
            self.phase = start_scan(ui.ctx(), path);
        }
    }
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
    fn new(tree: Tree) -> Self {
        Model {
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
            notice: None,
            hidden: Hidden::default(),
            revision: 0,
            layout: None,
            camera: Camera::default(),
        }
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

    fn status(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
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
        });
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
        if self.layout.as_ref().is_none_or(|l| l.key != key) {
            self.layout = Some(self.build_layout(ui.ctx(), key, area.size()));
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
            Drawn::City { blocks, world } => {
                let projection = Projection::new(
                    &self.camera,
                    *world,
                    [area.min.x, area.min.y, area.width(), area.height()],
                );
                let hovered = paint_city(
                    &painter,
                    &self.tree,
                    blocks,
                    *world,
                    &projection,
                    pointer,
                    self.selected,
                );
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
            self.camera.pan = [0.0, 0.0];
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
                    Drawn::City {
                        blocks,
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
                self.tree.remove(target);
                self.hidden.sync(&self.tree);
                self.revision += 1;
                self.selected = self.selected.and_then(|sel| match sel {
                    _ if self.tree.is_within(sel.node(), target) => None,
                    // Trashing a file shrinks its folder's (files) tile.
                    Item::Files { dir, .. } => layout::items(&self.tree, &self.hidden, dir)
                        .into_iter()
                        .find_map(|(item, _)| matches!(item, Item::Files { .. }).then_some(item)),
                    Item::Node(_) => Some(sel),
                });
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

const GROUND: Rgb = [30, 31, 36];
/// Floor height as a fraction of the city's width.
const FLOOR: f32 = 0.009;
/// The smallest a window bay or a facade course may be on screen.
const BAY_PX: f32 = 10.0;
const COURSE_PX: f32 = 3.0;

/// Paints the city back to front into one mesh and returns the block under
/// `pointer`, outlining it and the selected block. Each tower's roof carries
/// its folder's name.
fn paint_city(
    painter: &Painter,
    tree: &Tree,
    blocks: &[Block],
    world: Rect,
    projection: &Projection,
    pointer: Option<Pos2>,
    selected: Option<Item>,
) -> Option<usize> {
    let mut mesh = Mesh::default();
    let scale = world.w.max(world.h);
    let margin = scale * 0.03;
    let (x0, y0, x1, y1) = (
        world.x - margin,
        world.y - margin,
        world.x + world.w + margin,
        world.y + world.h + margin,
    );
    if let Some(ground) = project_quad(
        projection,
        &[[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]],
    ) {
        add_quad(&mut mesh, ground, rgb(GROUND));
    }

    let floor = scale * FLOOR;
    // Visible faces on screen, in paint order, for hit testing.
    let mut hits: Vec<(usize, [Pos2; 4])> = Vec::new();
    for i in city::paint_order(blocks, projection) {
        let b = &blocks[i];
        let fill = jitter(b.fill, i);
        for (n, (normal, corners)) in city::faces(b).into_iter().enumerate() {
            if !projection.faces(corners[0], normal) {
                continue;
            }
            let Some(quad) = project_quad(projection, &corners) else {
                continue;
            };
            let wall = n > 0;
            if !wall {
                match b.shape {
                    city::Shape::Platform => add_quad(&mut mesh, quad, rgb(fill)),
                    city::Shape::Tower => {
                        let roof = mix(roof_of(b.district), fill, 0.25);
                        add_quad(&mut mesh, quad, rgb(shade(roof, weathering(b.age_days))));
                        if b.district == District::Gallery {
                            park(&mut mesh, projection, &corners, i);
                        }
                    }
                }
            } else if b.shape == city::Shape::Platform {
                add_quad(&mut mesh, quad, rgb(shade(fill, wall_tone(normal))));
            } else {
                let face = Facade {
                    projection,
                    corners,
                    quad,
                    normal,
                    floor,
                    block: i,
                    weathering: weathering(b.age_days),
                };
                face.paint(&mut mesh, b.district);
            }
            let edge = Color32::from_black_alpha(if wall { 90 } else { 150 });
            for k in 0..4 {
                add_line(&mut mesh, quad[k], quad[(k + 1) % 4], 1.0, edge);
            }
            hits.push((i, quad));
            if !wall
                && b.shape == city::Shape::Tower
                && let Item::Node(id) = b.item
            {
                roof_sign(&mut mesh, painter, projection, &corners, &tree.node(id).name);
            }
        }
    }
    painter.add(Shape::mesh(mesh));

    let hovered = pointer.and_then(|p| {
        hits.iter()
            .rev()
            .find(|(_, q)| contains(q, p))
            .map(|&(i, _)| i)
    });
    let outline = |i: usize, stroke: Stroke| {
        for (_, q) in hits.iter().filter(|(j, _)| *j == i) {
            painter.add(Shape::closed_line(q.to_vec(), stroke));
        }
    };
    if let Some(s) = selected.and_then(|s| blocks.iter().position(|b| b.item == s)) {
        outline(s, Stroke::new(2.0, Color32::YELLOW));
    }
    if let Some(h) = hovered {
        outline(h, Stroke::new(1.5, Color32::WHITE));
    }
    hovered
}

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
    let layout = |pt: f32| {
        painter.layout_no_wrap(name.to_owned(), FontId::proportional(pt), Color32::WHITE)
    };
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

/// Brightness of a wall lit from the upper left of the default view.
fn wall_tone(normal: city::Vec3) -> f32 {
    let light = city::normalize([-0.45, -0.8, 0.0]);
    0.68 + 0.4 * city::dot(normal, light).max(0.0)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * t) as u8)
}

/// A roof for its district: glass, tar, grass, steel, shingles or gravel.
fn roof_of(district: District) -> Rgb {
    match district {
        District::Office => [92, 140, 176],
        District::Entertainment => [58, 36, 74],
        District::Gallery => [86, 148, 70],
        District::Warehouse => [176, 180, 182],
        District::Residential => [104, 58, 46],
        District::Mixed => [132, 130, 124],
    }
}

/// How much an untouched building has darkened: 1 when fresh, down to 0.72
/// after six years.
fn weathering(age_days: f32) -> f32 {
    1.0 - 0.28 * (age_days / (6.0 * 365.0)).clamp(0.0, 1.0)
}

/// Trees dotted over a gallery's rooftop park. `roof` runs round the top face.
fn park(mesh: &mut Mesh, projection: &Projection, roof: &[city::Vec3; 4], block: usize) {
    let at = |u: f32, v: f32| {
        city::lerp3(
            city::lerp3(roof[0], roof[1], u),
            city::lerp3(roof[3], roof[2], u),
            v,
        )
    };
    let crown = Color32::from_rgb(38, 96, 44);
    for k in 0..7 {
        let u = 0.12 + 0.76 * (hash(block, 100 + k) % 100) as f32 / 100.0;
        let v = 0.12 + 0.76 * (hash(block, 200 + k) % 100) as f32 / 100.0;
        let r = 0.06;
        if let Some(q) = project_quad(
            projection,
            &[at(u - r, v - r), at(u + r, v - r), at(u + r, v + r), at(u - r, v + r)],
        ) {
            add_quad(mesh, q, crown);
        }
    }
}

fn shade(c: Rgb, t: f32) -> Rgb {
    c.map(|v| (v as f32 * t).min(255.0) as u8)
}

/// One visible tower wall. `corners` run top left, top right, bottom right,
/// bottom left as seen from outside; `(u, v)` addresses the wall from the top
/// left, so details stay in perspective.
struct Facade<'a> {
    projection: &'a Projection,
    corners: [city::Vec3; 4],
    quad: [Pos2; 4],
    normal: city::Vec3,
    floor: f32,
    block: usize,
    weathering: f32,
}

const GLASS_SKY: Rgb = [168, 212, 240];
const GLASS_DEEP: Rgb = [22, 52, 78];
const CONCRETE: Rgb = [158, 154, 146];
const BRICK: Rgb = [146, 62, 44];
const STEEL: Rgb = [150, 158, 164];
const STONE: Rgb = [222, 214, 196];
const NIGHTCLUB: Rgb = [44, 30, 62];
const NEON_PINK: Rgb = [255, 64, 180];
const NEON_CYAN: Rgb = [60, 230, 255];
const WARM_LIGHT: Rgb = [255, 206, 130];

impl Facade<'_> {
    fn paint(&self, mesh: &mut Mesh, district: District) {
        // Neighbouring buildings of one district vary a little, like real ones.
        let vary = 0.88 + 0.24 * (hash(self.block, 3) % 100) as f32 / 100.0;
        let tone = wall_tone(self.normal) * vary * self.weathering;
        match district {
            District::Office => self.glass(mesh),
            District::Mixed => {
                add_quad(mesh, self.quad, rgb(shade(CONCRETE, tone)));
                self.windows(mesh, (0.22, 0.78, 0.25, 0.75), 2, 25);
            }
            District::Residential => {
                add_quad(mesh, self.quad, rgb(shade(BRICK, tone)));
                self.courses(mesh, false, Color32::from_black_alpha(45));
                self.windows(mesh, (0.32, 0.68, 0.3, 0.75), 2, 45);
                self.balconies(mesh);
            }
            District::Warehouse => {
                add_quad(mesh, self.quad, rgb(shade(STEEL, tone)));
                self.courses(mesh, true, Color32::from_black_alpha(40));
                self.strip(mesh, (0.0, 0.08, 1.0, 0.16), Color32::from_rgb(40, 48, 56));
                self.strip(
                    mesh,
                    (0.38, 0.55, 0.62, 1.0),
                    rgb(shade([96, 100, 104], tone)),
                );
            }
            District::Gallery => {
                add_quad(mesh, self.quad, rgb(shade(STONE, tone)));
                self.colonnade(mesh);
            }
            District::Entertainment => {
                add_quad(mesh, self.quad, rgb(shade(NIGHTCLUB, tone)));
                self.neon(mesh);
            }
        }
    }

    /// A slab under every other floor of windows, like balconies.
    fn balconies(&self, mesh: &mut Mesh) {
        let (cols, rows) = self.bays(2);
        if cols == 0 {
            return;
        }
        let slab = Color32::from_rgb(196, 190, 180);
        for r in (0..rows).step_by(2) {
            let v = (r as f32 + 0.78) / rows as f32;
            self.strip(mesh, (0.04, v, 0.96, v + 0.1 / rows as f32), slab);
        }
    }

    /// Tall, narrow gallery windows between stone columns, under a cornice.
    fn colonnade(&self, mesh: &mut Mesh) {
        self.strip(mesh, (0.0, 0.0, 1.0, 0.06), Color32::from_black_alpha(50));
        let (cols, _) = self.bays(2);
        let glass = Color32::from_rgb(46, 58, 70);
        for c in 0..cols {
            let u = c as f32 / cols as f32;
            let w = 1.0 / cols as f32;
            self.strip(mesh, (u + 0.3 * w, 0.14, u + 0.7 * w, 0.92), glass);
        }
    }

    /// Glowing signs in alternating colors, with a bright marquee at street
    /// level.
    fn neon(&self, mesh: &mut Mesh) {
        let (cols, rows) = self.bays(3);
        let colors = [NEON_PINK, NEON_CYAN, [255, 210, 60]];
        let first = hash(self.block, 5) as usize;
        for r in (1..rows).step_by(2) {
            let v = r as f32 / rows as f32;
            let c = colors[(first + r) % colors.len()];
            self.strip(
                mesh,
                (0.08, v - 0.012, 0.92, v + 0.012),
                Color32::from_rgba_unmultiplied(c[0], c[1], c[2], 220),
            );
        }
        let sign = (hash(self.block, 9) % 60) as f32 / 100.0;
        let tall = colors[first % colors.len()];
        self.strip(mesh, (sign + 0.15, 0.08, sign + 0.24, 0.6), rgb(tall));
        self.strip(mesh, (0.0, 0.86, 1.0, 0.94), rgb([255, 236, 170]));
        let bulbs = cols.max(1) * 4;
        for k in 0..bulbs {
            let u = (k as f32 + 0.5) / bulbs as f32;
            self.strip(
                mesh,
                (u - 0.01, 0.88, u + 0.01, 0.92),
                Color32::from_rgb(255, 120, 40),
            );
        }
    }

    /// A curtain wall: sky reflected at the top fading to deep water-blue,
    /// brighter at grazing angles, crossed by a sheen and thin mullions.
    fn glass(&self, mesh: &mut Mesh) {
        let mid = city::lerp3(self.corners[0], self.corners[2], 0.5);
        let to_eye = city::normalize([
            self.projection.eye[0] - mid[0],
            self.projection.eye[1] - mid[1],
            self.projection.eye[2] - mid[2],
        ]);
        let grazing = 1.0 - city::dot(to_eye, self.normal).clamp(0.0, 1.0);
        let reflect = 0.35 + 0.65 * grazing * grazing;
        let top = rgb(mix(GLASS_DEEP, GLASS_SKY, reflect));
        let bottom = rgb(mix(GLASS_DEEP, GLASS_SKY, reflect * 0.25));
        let base = mesh.vertices.len() as u32;
        for (p, c) in self.quad.into_iter().zip([top, top, bottom, bottom]) {
            mesh.colored_vertex(p, c);
        }
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);

        let start = 0.15 + 0.6 * (hash(self.block, 11) % 100) as f32 / 100.0;
        if let Some(q) = self.project(&[
            self.at(start, 0.0),
            self.at((start + 0.14).min(1.0), 0.0),
            self.at((start - 0.2).max(0.0), 1.0),
            self.at((start - 0.32).max(0.0), 1.0),
        ]) {
            add_quad(mesh, q, Color32::from_white_alpha(28));
        }

        let (cols, rows) = self.bays(3);
        let mullion = Color32::from_rgba_premultiplied(10, 20, 30, 110);
        for c in 1..cols {
            let u = c as f32 / cols as f32;
            self.strip(mesh, (u - 0.006, 0.0, u + 0.006, 1.0), mullion);
        }
        for r in 1..rows {
            let v = r as f32 / rows as f32;
            self.strip(mesh, (0.0, v - 0.01, 1.0, v + 0.01), mullion);
        }
    }

    /// Mortar courses for brick, or plank seams for wood, spaced so they stay
    /// a few pixels apart on screen.
    fn courses(&self, mesh: &mut Mesh, vertical: bool, color: Color32) {
        let (along, across) = if vertical {
            (self.screen_width(), self.screen_height())
        } else {
            (self.screen_height(), self.screen_width())
        };
        if across < BAY_PX {
            return;
        }
        let n = ((along / COURSE_PX) as usize).min(120);
        for k in 1..n {
            let t = k as f32 / n as f32;
            let half = 0.18 / n as f32;
            let r = if vertical {
                (t - half, 0.0, t + half, 1.0)
            } else {
                (0.0, t - half, 1.0, t + half)
            };
            self.strip(mesh, r, color);
        }
    }

    /// Punched windows, one row per floor. `bay` is the window's `(u0, u1,
    /// v0, v1)` within its cell; `wide` is floors per bay width.
    fn windows(&self, mesh: &mut Mesh, bay: (f32, f32, f32, f32), wide: usize, lit_pct: u32) {
        let (cols, rows) = self.bays(wide);
        if cols == 0 || rows == 0 {
            return;
        }
        let dark = Color32::from_rgb(24, 26, 34);
        let lit = rgb(WARM_LIGHT);
        for r in 0..rows {
            for c in 0..cols {
                let (u, v) = (c as f32, r as f32);
                let (cw, rh) = (cols as f32, rows as f32);
                let on = hash(self.block, r * 64 + c) % 100 < lit_pct;
                self.strip(
                    mesh,
                    (
                        (u + bay.0) / cw,
                        (v + bay.2) / rh,
                        (u + bay.1) / cw,
                        (v + bay.3) / rh,
                    ),
                    if on { lit } else { dark },
                );
            }
        }
    }

    /// Columns and floors of window bays, each bay `wide` floors across,
    /// thinned until every bay is at least `BAY_PX` on screen.
    fn bays(&self, wide: usize) -> (usize, usize) {
        let [tl, tr, _, bl] = self.corners;
        let width = ((tr[0] - tl[0]).powi(2) + (tr[1] - tl[1]).powi(2)).sqrt();
        let height = tl[2] - bl[2];
        let cols = ((width / (self.floor * wide as f32)) as usize)
            .min((self.screen_width() / BAY_PX) as usize)
            .min(14);
        let rows = ((height / self.floor) as usize)
            .min((self.screen_height() / BAY_PX) as usize)
            .min(36);
        (cols, rows)
    }

    fn screen_width(&self) -> f32 {
        self.quad[0].distance(self.quad[1])
    }

    fn screen_height(&self) -> f32 {
        self.quad[0].distance(self.quad[3])
    }

    fn at(&self, u: f32, v: f32) -> city::Vec3 {
        let [tl, tr, br, bl] = self.corners;
        city::lerp3(city::lerp3(tl, tr, u), city::lerp3(bl, br, u), v)
    }

    fn project(&self, points: &[city::Vec3; 4]) -> Option<[Pos2; 4]> {
        project_quad(self.projection, points)
    }

    fn strip(&self, mesh: &mut Mesh, (u0, v0, u1, v1): (f32, f32, f32, f32), color: Color32) {
        let points = [
            self.at(u0, v0),
            self.at(u1, v0),
            self.at(u1, v1),
            self.at(u0, v1),
        ];
        if let Some(q) = self.project(&points) {
            add_quad(mesh, q, color);
        }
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

fn add_line(mesh: &mut Mesh, a: Pos2, b: Pos2, width: f32, color: Color32) {
    let d = b - a;
    let len = d.length();
    if len < 0.5 {
        return;
    }
    let n = Vec2::new(-d.y, d.x) / len * (width / 2.0);
    add_quad(mesh, [a + n, b + n, b - n, a - n], color);
}

fn contains(q: &[Pos2; 4], p: Pos2) -> bool {
    let side = |a: Pos2, b: Pos2| (b - a).x * (p - a).y - (b - a).y * (p - a).x;
    let s: Vec<f32> = (0..4).map(|k| side(q[k], q[(k + 1) % 4])).collect();
    s.iter().all(|&v| v >= 0.0) || s.iter().all(|&v| v <= 0.0)
}

/// Nudges a block's color so neighbours of the same folder stay apart.
fn jitter(c: Rgb, block: usize) -> Rgb {
    let t = 0.9 + 0.2 * (hash(block, 7) % 100) as f32 / 100.0;
    c.map(|v| (v as f32 * t).min(255.0) as u8)
}

fn hash(a: usize, b: usize) -> u32 {
    let mut h = (a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (b as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    (h >> 32) as u32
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
    let rows = [
        (District::Office, GLASS_SKY),
        (District::Entertainment, NEON_PINK),
        (District::Gallery, STONE),
        (District::Warehouse, STEEL),
        (District::Residential, BRICK),
        (District::Mixed, CONCRETE),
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
