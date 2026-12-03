use crate::color::Rgb;
use crate::hidden::Hidden;
use crate::layout::{FolderTile, Item, Rect};
use crate::tree::{Kind, NodeId, Tree};

/// An opened folder is a slab its children stand on; anything else is a tower
/// whose height grows with the log of the files it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Platform,
    Tower,
}

/// One box of the city, in pre-order: block `i`'s subtree is `i..end`.
#[derive(Clone, Debug)]
pub struct Block {
    pub item: Item,
    pub rect: Rect,
    /// Height of the block's floor above the ground.
    pub z: f32,
    pub height: f32,
    pub shape: Shape,
    pub files: u64,
    pub district: District,
    /// Days since anything inside last changed.
    pub age_days: f32,
    pub fill: Rgb,
    pub end: usize,
}

impl Block {
    pub fn top(&self) -> f32 {
        self.z + self.height
    }
}

/// What a file holds, judged by its extension. `Video` covers music and
/// other audio too: everything a person watches or listens to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Video,
    Image,
    Data,
    Text,
    Program,
    Other,
}

impl FileKind {
    pub const ALL: [FileKind; 6] = [
        FileKind::Video,
        FileKind::Image,
        FileKind::Data,
        FileKind::Text,
        FileKind::Program,
        FileKind::Other,
    ];

    /// `ext` is lowercase without the dot, as `tree::extension_of` gives it.
    pub fn of(ext: &str) -> FileKind {
        match ext {
            "mp4" | "m4v" | "mov" | "avi" | "mkv" | "webm" | "wmv" | "flv" | "mpg" | "mpeg"
            | "3gp" | "mts" | "m2ts" | "vob" | "mp3" | "m4a" | "aac" | "flac" | "wav" | "ogg"
            | "opus" | "aiff" | "aif" | "alac" | "wma" | "mid" | "midi" | "mka" | "caf"
            | "ape" | "dsf" => FileKind::Video,
            "jpg" | "jpeg" | "png" | "gif" | "bmp" | "tif" | "tiff" | "webp" | "heic" | "heif"
            | "avif" | "svg" | "ico" | "icns" | "psd" | "raw" | "dng" | "cr2" | "cr3" | "nef"
            | "arw" | "orf" | "raf" => FileKind::Image,
            "csv" | "tsv" | "json" | "jsonl" | "ndjson" | "parquet" | "arrow" | "feather"
            | "avro" | "orc" | "db" | "sqlite" | "sqlite3" | "mdb" | "h5" | "hdf5" | "npy"
            | "npz" | "pkl" | "pickle" | "mat" | "xls" | "xlsx" | "dat" | "bak" | "zip" | "tar"
            | "gz" | "tgz" | "bz2" | "xz" | "zst" | "7z" | "rar" | "iso" | "dmg" | "img"
            | "vmdk" | "qcow2" | "pack" | "idx" | "ldb" | "sst" => FileKind::Data,
            "txt" | "md" | "markdown" | "rst" | "org" | "tex" | "rtf" | "pdf" | "doc"
            | "docx" | "odt" | "pages" | "epub" | "log" | "html" | "htm" | "css" | "scss"
            | "xml" | "yaml" | "yml" | "toml" | "ini" | "cfg" | "conf" | "rs" | "c" | "h"
            | "cc" | "cpp" | "hpp" | "m" | "mm" | "swift" | "go" | "py" | "rb" | "js" | "mjs"
            | "cjs" | "ts" | "tsx" | "jsx" | "java" | "kt" | "scala" | "cs" | "php" | "lua"
            | "sh" | "zsh" | "bash" | "fish" | "pl" | "r" | "sql" | "vue" | "svelte" => {
                FileKind::Text
            }
            "exe" | "dll" | "so" | "dylib" | "a" | "lib" | "o" | "obj" | "bin" | "elf" | "app"
            | "class" | "jar" | "war" | "wasm" | "pyc" | "pyo" | "rlib" | "rmeta" | "node"
            | "msi" | "pkg" | "deb" | "rpm" | "apk" | "ipa" | "dsym" | "pdb" | "framework"
            | "kext" | "car" | "nib" | "metallib" => FileKind::Program,
            _ => FileKind::Other,
        }
    }
}

/// File counts by `FileKind`, indexed by the kind's position in `ALL`.
pub type Mix = [u64; FileKind::ALL.len()];

/// The kind of building a folder becomes, from what most of its files are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum District {
    /// Mostly programs and binaries: glass office towers.
    Office,
    /// Mostly video and audio: a neon-lit entertainment strip.
    Entertainment,
    /// Mostly images: a stone gallery under a rooftop park.
    Gallery,
    /// Mostly data and archives: low corrugated-metal sheds.
    Warehouse,
    /// Mostly text and source: brick apartment blocks.
    Residential,
    /// No kind holds a majority.
    Mixed,
}

impl District {
    /// The district of a folder whose files number `mix` by kind. A kind must
    /// hold more than half the files to claim it.
    pub fn of(mix: &Mix) -> District {
        let total: u64 = mix.iter().sum();
        let Some((kind, &n)) = FileKind::ALL.iter().zip(mix).max_by_key(|&(_, n)| n) else {
            return District::Mixed;
        };
        if 2 * n <= total {
            return District::Mixed;
        }
        match kind {
            FileKind::Video => District::Entertainment,
            FileKind::Image => District::Gallery,
            FileKind::Data => District::Warehouse,
            FileKind::Text => District::Residential,
            FileKind::Program => District::Office,
            FileKind::Other => District::Mixed,
        }
    }

    /// How tall its towers stand next to an office of the same file count.
    pub fn stature(self) -> f32 {
        match self {
            District::Warehouse => 0.5,
            District::Gallery => 0.7,
            District::Entertainment => 0.85,
            District::Office | District::Residential | District::Mixed => 1.0,
        }
    }
}

/// What a node holds, leaving out hidden folders: its files by kind and the
/// newest modification time of it or anything below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stat {
    pub mix: Mix,
    pub latest: i64,
}

impl Stat {
    pub fn files(&self) -> u64 {
        self.mix.iter().sum()
    }

    fn add(&mut self, other: &Stat) {
        for (a, b) in self.mix.iter_mut().zip(other.mix) {
            *a += b;
        }
        self.latest = self.latest.max(other.latest);
    }
}

/// Per world unit of `scale`: tower height per e-fold of file count, slab
/// thickness, and the smallest tower.
const TOWER_PER_LN: f32 = 0.028;
const PLATFORM: f32 = 0.006;
const MIN_TOWER: f32 = 0.004;
/// Street width between top-level blocks; each level down narrows it.
const STREET: f32 = 0.03;
const STREET_NARROWING: f32 = 0.5;
/// The most of a block's shorter side its streets may take, so small blocks
/// keep a footprint.
const STREET_MAX_SHARE: f32 = 0.1;

/// Stats for every node. Relies on the scanner's breadth-first ids, where
/// every child id is greater than its parent's.
pub fn stats(tree: &Tree, hidden: &Hidden) -> Vec<Stat> {
    let kinds: Vec<usize> = tree
        .exts
        .names
        .iter()
        .map(|name| {
            let kind = FileKind::of(name);
            FileKind::ALL.iter().position(|&k| k == kind).unwrap()
        })
        .collect();
    let mut stats: Vec<Stat> = tree
        .nodes
        .iter()
        .map(|n| {
            let mut mix = Mix::default();
            if let Kind::File { ext } = n.kind {
                mix[kinds[ext.0 as usize]] = 1;
            }
            Stat {
                mix,
                latest: n.modified,
            }
        })
        .collect();
    for i in (1..tree.nodes.len()).rev() {
        let id = NodeId(i as u32);
        if hidden.contains(id) {
            continue;
        }
        if let Some(parent) = tree.node(id).parent {
            let child = stats[i];
            stats[parent.0 as usize].add(&child);
        }
    }
    stats
}

/// Height of a tower holding `files` files in a city `scale` units across.
pub fn tower_height(files: u64, scale: f32) -> f32 {
    (scale * TOWER_PER_LN * (1.0 + files as f32).ln()).max(scale * MIN_TOWER)
}

/// Raises the folder layout into blocks. A tile with a header was opened, so
/// it becomes a platform under its children. `now` is in Unix seconds.
pub fn build(
    tree: &Tree,
    stats: &[Stat],
    tiles: &[FolderTile],
    fills: &[Rgb],
    scale: f32,
    now: i64,
) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::with_capacity(tiles.len());
    // Indices of the open platforms above the current tile.
    let mut stack: Vec<usize> = Vec::new();
    for (tile, &fill) in tiles.iter().zip(fills) {
        while let Some(&top) = stack.last() {
            if tiles[top].depth < tile.depth {
                break;
            }
            blocks[top].end = blocks.len();
            stack.pop();
        }
        let z = stack.last().map_or(0.0, |&p| blocks[p].top());
        let stat = match tile.item {
            Item::Node(id) => stats[id.0 as usize],
            Item::Files { dir, .. } => tree
                .children(dir)
                .filter(|&c| matches!(tree.node(c).kind, Kind::File { .. }))
                .fold(
                    Stat {
                        mix: Mix::default(),
                        latest: 0,
                    },
                    |mut acc, c| {
                        acc.add(&stats[c.0 as usize]);
                        acc
                    },
                ),
        };
        let files = stat.files();
        let district = District::of(&stat.mix);
        let shape = if tile.header.is_some() {
            Shape::Platform
        } else {
            Shape::Tower
        };
        let height = match shape {
            Shape::Platform => scale * PLATFORM,
            Shape::Tower => tower_height(files, scale) * district.stature(),
        };
        blocks.push(Block {
            item: tile.item,
            rect: with_streets(
                stack.last().map_or(tile.rect, |&p| within(tile.rect, blocks[p].rect)),
                tile.depth,
                scale,
            ),
            z,
            height,
            shape,
            files,
            district,
            age_days: (now - stat.latest).max(0) as f32 / 86_400.0,
            fill,
            end: blocks.len() + 1,
        });
        if shape == Shape::Platform {
            stack.push(blocks.len() - 1);
        }
    }
    for p in stack {
        blocks[p].end = blocks.len();
    }
    blocks
}

/// `rect` shrunk on every side by half a street, so neighbouring blocks stand
/// a street apart. Streets narrow with `depth`, which starts at 1.
fn with_streets(rect: Rect, depth: u8, scale: f32) -> Rect {
    let street = scale * STREET * STREET_NARROWING.powi(depth.max(1) as i32 - 1);
    let half = (street / 2.0).min(rect.w.min(rect.h) * STREET_MAX_SHARE);
    Rect {
        x: rect.x + half,
        y: rect.y + half,
        w: rect.w - 2.0 * half,
        h: rect.h - 2.0 * half,
    }
}

/// `rect` cut to fit inside `outer`, so a child never overhangs the platform
/// its streets narrowed.
fn within(rect: Rect, outer: Rect) -> Rect {
    let x = rect.x.max(outer.x);
    let y = rect.y.max(outer.y);
    Rect {
        x,
        y,
        w: ((rect.x + rect.w).min(outer.x + outer.w) - x).max(0.0),
        h: ((rect.y + rect.h).min(outer.y + outer.h) - y).max(0.0),
    }
}

pub type Vec3 = [f32; 3];

/// An orbit camera around the middle of the city. `yaw` and `pitch` are in
/// radians; `pan` shifts the point it orbits, in world units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub pan: [f32; 2],
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            yaw: 1.15,
            pitch: 0.62,
            zoom: 1.0,
            pan: [0.0, 0.0],
        }
    }
}

pub const MIN_PITCH: f32 = 0.12;
pub const MAX_PITCH: f32 = 1.5;
const FOV: f32 = 0.8;
const NEAR: f32 = 1e-3;

/// A camera fixed for one frame, mapping world points to screen points.
pub struct Projection {
    pub eye: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    focal: f32,
    center: [f32; 2],
    near: f32,
}

impl Projection {
    /// `world` is the city's footprint; `screen` is the viewport's
    /// `[x, y, w, h]`. The world's y axis points away from the default view, so
    /// the city reads the same way round as the flat folder view.
    pub fn new(camera: &Camera, world: Rect, screen: [f32; 4]) -> Self {
        let scale = world.w.max(world.h);
        let target = [
            world.x + world.w / 2.0 + camera.pan[0],
            world.y + world.h / 2.0 + camera.pan[1],
            0.0,
        ];
        let distance = scale * 1.7 / camera.zoom;
        let (sp, cp) = camera.pitch.sin_cos();
        let (sy, cy) = camera.yaw.sin_cos();
        let offset = [cp * cy * distance, cp * sy * distance, sp * distance];
        let eye = add(target, offset);
        let forward = normalize(scale_v(offset, -1.0));
        let right = normalize(cross([0.0, 0.0, 1.0], forward));
        let up = cross(forward, right);
        let focal = screen[2].min(screen[3]) / (2.0 * (FOV / 2.0).tan());
        Projection {
            eye,
            right,
            up,
            forward,
            focal,
            center: [screen[0] + screen[2] / 2.0, screen[1] + screen[3] / 2.0],
            near: scale * NEAR,
        }
    }

    /// Screen position of `p`, or `None` when it is behind the camera.
    pub fn project(&self, p: Vec3) -> Option<[f32; 2]> {
        let v = sub(p, self.eye);
        let depth = dot(v, self.forward);
        if depth < self.near {
            return None;
        }
        Some([
            self.center[0] + dot(v, self.right) / depth * self.focal,
            self.center[1] - dot(v, self.up) / depth * self.focal,
        ])
    }

    /// Whether the face through `point` with outward `normal` faces the eye.
    pub fn faces(&self, point: Vec3, normal: Vec3) -> bool {
        dot(sub(self.eye, point), normal) > 0.0
    }

    /// Ground distance from the eye to the middle of `r`, for painter's order.
    pub fn ground_distance(&self, r: &Rect) -> f32 {
        let dx = r.x + r.w / 2.0 - self.eye[0];
        let dy = r.y + r.h / 2.0 - self.eye[1];
        dx * dx + dy * dy
    }
}

/// Block indices back to front. A child stands on its parent and never hides
/// it from a camera above the ground, so each block is drawn before its
/// subtree; siblings are drawn farthest first, each with its whole subtree.
pub fn paint_order(blocks: &[Block], projection: &Projection) -> Vec<usize> {
    let mut order = Vec::with_capacity(blocks.len());
    visit(blocks, projection, 0, blocks.len(), &mut order);
    order
}

fn visit(blocks: &[Block], projection: &Projection, from: usize, to: usize, out: &mut Vec<usize>) {
    let mut siblings = Vec::new();
    let mut i = from;
    while i < to {
        siblings.push(i);
        i = blocks[i].end;
    }
    siblings.sort_by(|&a, &b| {
        let da = projection.ground_distance(&blocks[a].rect);
        let db = projection.ground_distance(&blocks[b].rect);
        db.total_cmp(&da)
    });
    for s in siblings {
        out.push(s);
        visit(blocks, projection, s + 1, blocks[s].end, out);
    }
}

/// The faces of a block as world-space quads with outward normals: the top
/// first, then the four walls.
pub fn faces(b: &Block) -> [(Vec3, [Vec3; 4]); 5] {
    let Rect { x, y, w, h } = b.rect;
    let (x1, y1, z0, z1) = (x + w, y + h, b.z, b.top());
    [
        (
            [0.0, 0.0, 1.0],
            [[x, y, z1], [x1, y, z1], [x1, y1, z1], [x, y1, z1]],
        ),
        (
            [0.0, -1.0, 0.0],
            [[x, y, z1], [x1, y, z1], [x1, y, z0], [x, y, z0]],
        ),
        (
            [1.0, 0.0, 0.0],
            [[x1, y, z1], [x1, y1, z1], [x1, y1, z0], [x1, y, z0]],
        ),
        (
            [0.0, 1.0, 0.0],
            [[x1, y1, z1], [x, y1, z1], [x, y1, z0], [x1, y1, z0]],
        ),
        (
            [-1.0, 0.0, 0.0],
            [[x, y1, z1], [x, y, z1], [x, y, z0], [x, y1, z0]],
        ),
    ]
}

pub fn lerp3(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale_v(a: Vec3, s: f32) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn normalize(v: Vec3) -> Vec3 {
    let len = dot(v, v).sqrt();
    scale_v(v, 1.0 / len)
}
