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
            | "opus" | "aiff" | "aif" | "alac" | "wma" | "mid" | "midi" | "mka" | "caf" | "ape"
            | "dsf" => FileKind::Video,
            "jpg" | "jpeg" | "png" | "gif" | "bmp" | "tif" | "tiff" | "webp" | "heic" | "heif"
            | "avif" | "svg" | "ico" | "icns" | "psd" | "raw" | "dng" | "cr2" | "cr3" | "nef"
            | "arw" | "orf" | "raf" => FileKind::Image,
            "csv" | "tsv" | "json" | "jsonl" | "ndjson" | "parquet" | "arrow" | "feather"
            | "avro" | "orc" | "db" | "sqlite" | "sqlite3" | "mdb" | "h5" | "hdf5" | "npy"
            | "npz" | "pkl" | "pickle" | "mat" | "xls" | "xlsx" | "dat" | "bak" | "zip" | "tar"
            | "gz" | "tgz" | "bz2" | "xz" | "zst" | "7z" | "rar" | "iso" | "dmg" | "img"
            | "vmdk" | "qcow2" | "pack" | "idx" | "ldb" | "sst" => FileKind::Data,
            "txt" | "md" | "markdown" | "rst" | "org" | "tex" | "rtf" | "pdf" | "doc" | "docx"
            | "odt" | "pages" | "epub" | "log" | "html" | "htm" | "css" | "scss" | "xml"
            | "yaml" | "yml" | "toml" | "ini" | "cfg" | "conf" | "rs" | "c" | "h" | "cc"
            | "cpp" | "hpp" | "m" | "mm" | "swift" | "go" | "py" | "rb" | "js" | "mjs" | "cjs"
            | "ts" | "tsx" | "jsx" | "java" | "kt" | "scala" | "cs" | "php" | "lua" | "sh"
            | "zsh" | "bash" | "fish" | "pl" | "r" | "sql" | "vue" | "svelte" => FileKind::Text,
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
    /// Mostly images: a low stone gallery.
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
                stack
                    .last()
                    .map_or(tile.rect, |&p| within(tile.rect, blocks[p].rect)),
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

/// Width of the streets between blocks at `depth`, which starts at 1, in a
/// city `scale` units across.
pub fn street_width(depth: u8, scale: f32) -> f32 {
    scale * STREET * STREET_NARROWING.powi(depth.max(1) as i32 - 1)
}

/// The streets of a city as a grid over its footprint, for the shader to
/// paint kerbs, lane lines and crossings from.
pub struct StreetMap {
    pub size: [u32; 2],
    /// Row by row from the footprint's low corner, one texel each:
    /// - distance to the kerb as a share of the street's width, up to 1;
    /// - the street's width as a share of the widest street, 0 under a tower;
    /// - 1 where two streets cross;
    /// - a zebra crossing: 0.5 across a street running along x, 1 along y.
    pub texels: Vec<[u8; 4]>,
}

/// Texels across the street map's longer side.
pub const STREET_TEXELS: u32 = 1024;
/// A run of street longer than this many widths, both ways, is a junction.
const JUNCTION_RUN: f32 = 1.6;
/// How far a zebra crossing reaches out of a junction, in street widths.
const CROSSING_REACH: f32 = 0.45;

impl StreetMap {
    pub fn new(blocks: &[Block], world: Rect, texels: u32) -> StreetMap {
        let scale = world.w.max(world.h);
        let texel = scale / texels as f32;
        let nx = ((world.w / texel).round() as usize).max(1);
        let ny = ((world.h / texel).round() as usize).max(1);
        const GROUND: u32 = u32::MAX;

        // What each texel's centre stands on: the deepest block over it.
        let mut owner = vec![GROUND; nx * ny];
        let mut depth = vec![0u8; blocks.len()];
        for_each_with_parent(blocks, |i, parent| {
            depth[i] = parent.map_or(1, |p| depth[p] + 1);
            let r = blocks[i].rect;
            let span = |lo: f32, len: f32, n: usize| {
                let a = ((lo / texel - 0.5).ceil().max(0.0) as usize).min(n);
                let b = (((lo + len) / texel - 0.5).ceil().max(0.0) as usize).min(n);
                a..b
            };
            for y in span(r.y - world.y, r.h, ny) {
                for x in span(r.x - world.x, r.w, nx) {
                    owner[y * nx + x] = i as u32;
                }
            }
        });
        let width = |o: u32| -> f32 {
            match o {
                GROUND => street_width(1, scale),
                o => match blocks[o as usize].shape {
                    Shape::Platform => street_width(depth[o as usize] + 1, scale),
                    Shape::Tower => 0.0,
                },
            }
        };

        // Squared texel distance to the nearest texel on an owner's edge.
        let mut far = vec![f32::INFINITY; nx * ny];
        for y in 0..ny {
            for x in 0..nx {
                let o = owner[y * nx + x];
                let differs = |x2: usize, y2: usize| owner[y2 * nx + x2] != o;
                if (x > 0 && differs(x - 1, y))
                    || (x + 1 < nx && differs(x + 1, y))
                    || (y > 0 && differs(x, y - 1))
                    || (y + 1 < ny && differs(x, y + 1))
                {
                    far[y * nx + x] = 0.0;
                }
            }
        }
        distance_transform(&mut far, nx, ny);

        // How long the run of the same surface through each texel is, each way.
        let runs = |along_x: bool| -> Vec<u32> {
            let (n, m) = if along_x { (ny, nx) } else { (nx, ny) };
            let at = |line: usize, k: usize| {
                if along_x {
                    line * nx + k
                } else {
                    k * nx + line
                }
            };
            let mut run = vec![0u32; nx * ny];
            for line in 0..n {
                let mut start = 0;
                for k in 1..=m {
                    if k == m || owner[at(line, k)] != owner[at(line, start)] {
                        for j in start..k {
                            run[at(line, j)] = (k - start) as u32;
                        }
                        start = k;
                    }
                }
            }
            run
        };
        let (run_x, run_y) = (runs(true), runs(false));
        let wide = |i: usize, run: &[u32]| run[i] as f32 * texel > JUNCTION_RUN * width(owner[i]);
        let junction: Vec<bool> = (0..nx * ny)
            .map(|i| width(owner[i]) > 0.0 && wide(i, &run_x) && wide(i, &run_y))
            .collect();

        // Texels this close along their street to a junction of the same
        // surface are a zebra crossing.
        let mut zebra = vec![0u8; nx * ny];
        for along_x in [true, false] {
            let (n, m) = if along_x { (ny, nx) } else { (nx, ny) };
            let at = |line: usize, k: usize| {
                if along_x {
                    line * nx + k
                } else {
                    k * nx + line
                }
            };
            let run = if along_x { &run_y } else { &run_x };
            for line in 0..n {
                for forward in [true, false] {
                    let mut last: Option<(usize, u32)> = None;
                    for step in 0..m {
                        let k = if forward { step } else { m - 1 - step };
                        let i = at(line, k);
                        let o = owner[i];
                        if junction[i] {
                            last = Some((step, o));
                            continue;
                        }
                        let reach = CROSSING_REACH * width(o) / texel;
                        let near =
                            last.is_some_and(|(s, lo)| lo == o && ((step - s) as f32) <= reach);
                        let across = !wide(i, run);
                        if near && across && width(o) > 0.0 {
                            zebra[i] = if along_x { 128 } else { 255 };
                        }
                    }
                }
            }
        }

        let unit = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let widest = street_width(1, scale);
        let texels = (0..nx * ny)
            .map(|i| {
                let w = width(owner[i]);
                let d = (far[i].sqrt() + 0.5) * texel;
                [
                    if w > 0.0 { unit(d / w) } else { 0 },
                    unit(w / widest),
                    if junction[i] { 255 } else { 0 },
                    zebra[i],
                ]
            })
            .collect();
        StreetMap {
            size: [nx as u32, ny as u32],
            texels,
        }
    }
}

/// Turns `f`, 0 at seeds and infinite elsewhere, into the squared distance to
/// the nearest seed, after Felzenszwalb and Huttenlocher.
fn distance_transform(f: &mut [f32], nx: usize, ny: usize) {
    let mut line = Vec::new();
    for x in 0..nx {
        line.clear();
        line.extend((0..ny).map(|y| f[y * nx + x]));
        let d = transform_1d(&line);
        for y in 0..ny {
            f[y * nx + x] = d[y];
        }
    }
    for y in 0..ny {
        let d = transform_1d(&f[y * nx..(y + 1) * nx]);
        f[y * nx..(y + 1) * nx].copy_from_slice(&d);
    }
}

fn transform_1d(f: &[f32]) -> Vec<f32> {
    let n = f.len();
    let mut d = vec![f32::INFINITY; n];
    // The parabolas of the lower envelope, and where each takes over.
    let mut v: Vec<usize> = Vec::with_capacity(n);
    let mut z: Vec<f32> = Vec::with_capacity(n + 1);
    for q in 0..n {
        if !f[q].is_finite() {
            continue;
        }
        loop {
            let Some(&p) = v.last() else {
                v.push(q);
                z.push(f32::NEG_INFINITY);
                break;
            };
            let s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2.0 * (q - p) as f32);
            if s <= *z.last().unwrap() {
                v.pop();
                z.pop();
            } else {
                v.push(q);
                z.push(s);
                break;
            }
        }
    }
    if v.is_empty() {
        return d;
    }
    z.push(f32::INFINITY);
    let mut k = 0;
    for (q, out) in d.iter_mut().enumerate() {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let p = v[k];
        *out = (q as f32 - p as f32).powi(2) + f[p];
    }
    d
}

/// `rect` shrunk on every side by half a street, so neighbouring blocks stand
/// a street apart. Streets narrow with `depth`, which starts at 1.
fn with_streets(rect: Rect, depth: u8, scale: f32) -> Rect {
    let street = street_width(depth, scale);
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
    half: [f32; 2],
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
            half: [screen[2] / 2.0, screen[3] / 2.0],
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

    /// The world-to-clip matrix the GPU draws with, column-major. It puts every
    /// point where `project` does on the viewport `screen` given to `new`, with
    /// an infinite far plane and depth reversed: 1 at the near plane, falling
    /// toward 0 with distance.
    pub fn view_proj(&self) -> [[f32; 4]; 4] {
        let sx = self.focal / self.half[0];
        let sy = self.focal / self.half[1];
        let rows = [
            row(scale_v(self.right, sx), -dot(self.eye, self.right) * sx),
            row(scale_v(self.up, sy), -dot(self.eye, self.up) * sy),
            [0.0, 0.0, 0.0, self.near],
            row(self.forward, -dot(self.eye, self.forward)),
        ];
        std::array::from_fn(|c| std::array::from_fn(|r| rows[r][c]))
    }

    /// Distance from the eye to the near plane.
    pub fn near(&self) -> f32 {
        self.near
    }

    /// The view's right, up and forward axes, the first two scaled so that
    /// `forward + right * x + up * y` runs through normalized device
    /// coordinates `(x, y)`.
    pub fn axes(&self) -> [Vec3; 3] {
        [
            scale_v(self.right, self.half[0] / self.focal),
            scale_v(self.up, self.half[1] / self.focal),
            self.forward,
        ]
    }

    /// The ray from the eye through screen point `p`, as origin and unit
    /// direction.
    pub fn ray(&self, p: [f32; 2]) -> (Vec3, Vec3) {
        let x = (p[0] - self.center[0]) / self.focal;
        let y = (self.center[1] - p[1]) / self.focal;
        let dir = add(
            self.forward,
            add(scale_v(self.right, x), scale_v(self.up, y)),
        );
        (self.eye, normalize(dir))
    }
}

fn row(v: Vec3, w: f32) -> [f32; 4] {
    [v[0], v[1], v[2], w]
}

/// Floor height as a share of the city's width.
pub const FLOOR: f32 = 0.009;

/// Where the low evening sun stands, toward it from the city: a little north
/// of west in the world's axes, so the default view sees one wall of each
/// tower lit warm and the next in shade.
pub fn sun() -> Vec3 {
    let (azimuth, elevation) = (2.85_f32, 0.24_f32);
    let (se, ce) = elevation.sin_cos();
    [ce * azimuth.cos(), ce * azimuth.sin(), se]
}

/// What a part of a building is made of. Each draws differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    /// The paved top of an opened folder.
    Plaza,
    /// A tower's body, dressed for its district.
    Facade(District),
    /// Machinery on a roof: a penthouse, a water tank, air handlers.
    Equipment,
    /// A spire or antenna crowning a tall tower.
    Mast,
}

impl Material {
    /// The number the shader switches on.
    pub fn id(self) -> u32 {
        match self {
            Material::Plaza => 0,
            Material::Facade(District::Office) => 1,
            Material::Facade(District::Entertainment) => 2,
            Material::Facade(District::Gallery) => 3,
            Material::Facade(District::Warehouse) => 4,
            Material::Facade(District::Residential) => 5,
            Material::Facade(District::Mixed) => 6,
            Material::Equipment => 8,
            Material::Mast => 9,
        }
    }
}

/// One box of a building: `min` is its lowest corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub min: Vec3,
    pub size: Vec3,
    pub material: Material,
    pub block: usize,
}

impl Part {
    pub fn top(&self) -> f32 {
        self.min[2] + self.size[2]
    }

    /// Where along the ray `origin + t * dir` it first enters the box, if it
    /// does in front of the origin.
    pub fn hit(&self, origin: Vec3, dir: Vec3) -> Option<f32> {
        let (mut near, mut far) = (0.0_f32, f32::INFINITY);
        for a in 0..3 {
            let lo = self.min[a];
            let hi = lo + self.size[a];
            if dir[a].abs() < 1e-12 {
                if origin[a] < lo || origin[a] > hi {
                    return None;
                }
                continue;
            }
            let (t0, t1) = ((lo - origin[a]) / dir[a], (hi - origin[a]) / dir[a]);
            near = near.max(t0.min(t1));
            far = far.min(t0.max(t1));
            if near > far {
                return None;
            }
        }
        Some(near)
    }
}

/// The parts the blocks are built from, block by block. A platform is one
/// slab. A tower steps back as it rises, the more so the more slender it is.
/// Every part stays over its block's footprint, and the same blocks always
/// give the same city.
pub fn massing(blocks: &[Block], scale: f32) -> Vec<Part> {
    let floor = scale * FLOOR;
    let mut parts = Vec::with_capacity(blocks.len() * 2);
    for (i, b) in blocks.iter().enumerate() {
        match b.shape {
            Shape::Platform => parts.push(Part {
                min: [b.rect.x, b.rect.y, b.z],
                size: [b.rect.w, b.rect.h, b.height],
                material: Material::Plaza,
                block: i,
            }),
            Shape::Tower => tower(b, i, floor, &mut parts),
        }
    }
    parts
}

/// Towers at least this many floors tall may stand on a podium; at least
/// this many may carry a crown and a mast.
const PODIUM_FLOORS: f32 = 10.0;
const CROWN_FLOORS: f32 = 30.0;

fn tower(b: &Block, i: usize, floor: f32, parts: &mut Vec<Part>) {
    // Seeded by what the block stands for, so a folder keeps its setbacks
    // under any view root.
    let seed = match b.item {
        Item::Node(id) => 2 * id.0 as usize,
        Item::Files { dir, .. } => 2 * dir.0 as usize + 1,
    };
    let rnd = |k: usize| (hash(seed, k) % 10_000) as f32 / 10_000.0;
    let side = b.rect.w.min(b.rect.h);
    if side <= 0.0 || b.height <= 0.0 {
        return;
    }
    let slender = b.height / side;
    let low = matches!(b.district, District::Warehouse | District::Gallery);
    let mut tiers = if low || b.height < 6.0 * floor {
        1
    } else if slender > 3.0 {
        3
    } else if slender > 1.2 {
        2
    } else {
        1
    };
    if tiers > 1 && rnd(1) < 0.25 {
        tiers -= 1;
    }
    let tall = !low && b.height >= CROWN_FLOORS * floor;
    let crown = if tall && b.district == District::Office {
        2.0 * floor
    } else {
        0.0
    };

    let facade = Material::Facade(b.district);
    let mut rect = b.rect;
    let mut z = b.z;
    let mut left = b.height - crown;
    if !low && b.height >= PODIUM_FLOORS * floor && rnd(2) < 0.7 {
        let h = (2.0 + (rnd(3) * 3.0).floor()) * floor;
        parts.push(slab(rect, z, h, facade, i));
        z += h;
        left -= h;
        rect = step_in(rect, side, |k| 0.08 + 0.07 * rnd(30 + k));
    }
    for t in 0..tiers {
        // Another tier needs a floor of its own above at least one of this.
        let last = t + 1 == tiers || left < 2.0 * floor;
        let h = if last {
            left
        } else {
            let h = left * (0.5 + 0.2 * rnd(10 + t));
            ((h / floor).round() * floor).clamp(floor, left - floor)
        };
        parts.push(slab(rect, z, h, facade, i));
        z += h;
        left -= h;
        if last {
            break;
        }
        // Step in by a different share on each side, never below a third
        // of the footprint.
        rect = step_in(rect, side, |k| 0.05 + 0.09 * rnd(20 + 4 * t + k));
    }
    if crown > 0.0 {
        let top = step_in(rect, side, |_| 0.2);
        if top == rect {
            parts.last_mut().unwrap().size[2] += crown;
        } else {
            parts.push(slab(top, z, crown, facade, i));
            rect = top;
        }
        z += crown;
    }

    let mut taken: Vec<Rect> = Vec::new();
    if tall && (b.district == District::Office || rnd(50) < 0.5) {
        let w = (rect.w.min(rect.h) * 0.08).min(floor * 0.6);
        let mast = Rect {
            x: rect.x + (rect.w - w) / 2.0,
            y: rect.y + (rect.h - w) / 2.0,
            w,
            h: w,
        };
        parts.push(slab(
            mast,
            z,
            (3.0 + 3.0 * rnd(51)) * floor,
            Material::Mast,
            i,
        ));
        taken.push(mast);
    }
    // Roof machinery, sized in floors: width, depth, height.
    let pieces: &[[f32; 3]] = match b.district {
        District::Warehouse | District::Gallery => &[],
        District::Residential => &[[2.2, 1.6, 1.0], [1.0, 1.0, 1.4]],
        _ => &[[2.4, 1.8, 1.1], [1.2, 0.8, 0.5], [1.2, 0.8, 0.5]],
    };
    let lip = floor * 0.3;
    let inner = Rect {
        x: rect.x + lip,
        y: rect.y + lip,
        w: rect.w - 2.0 * lip,
        h: rect.h - 2.0 * lip,
    };
    let gap = floor * 0.15;
    for (k, &[pw, pd, ph]) in pieces.iter().enumerate() {
        if k > 0 && rnd(60 + k) < 0.3 {
            continue;
        }
        let (w, d) = if rnd(70 + k) < 0.5 {
            (pw * floor, pd * floor)
        } else {
            (pd * floor, pw * floor)
        };
        if inner.w < w || inner.h < d {
            continue;
        }
        let spot = (0..6).map(|a| Rect {
            x: inner.x + rnd(80 + 8 * k + a) * (inner.w - w),
            y: inner.y + rnd(130 + 8 * k + a) * (inner.h - d),
            w,
            h: d,
        });
        let free = |r: &Rect| {
            taken.iter().all(|t| {
                r.x + r.w + gap <= t.x
                    || t.x + t.w + gap <= r.x
                    || r.y + r.h + gap <= t.y
                    || t.y + t.h + gap <= r.y
            })
        };
        if let Some(r) = spot.into_iter().find(free) {
            parts.push(slab(r, z, ph * floor, Material::Equipment, i));
            taken.push(r);
        }
    }
}

fn slab(rect: Rect, z: f32, h: f32, material: Material, block: usize) -> Part {
    Part {
        min: [rect.x, rect.y, z],
        size: [rect.w, rect.h, h],
        material,
        block,
    }
}

/// `rect` stepped in on its four sides (west, east, south, north) by `share`
/// of its width or depth, unless that would leave less than a third of
/// `side` either way.
fn step_in(rect: Rect, side: f32, share: impl Fn(usize) -> f32) -> Rect {
    let (l, r) = (rect.w * share(0), rect.w * share(1));
    let (n, s) = (rect.h * share(2), rect.h * share(3));
    if rect.w - l - r > side / 3.0 && rect.h - n - s > side / 3.0 {
        Rect {
            x: rect.x + l,
            y: rect.y + n,
            w: rect.w - l - r,
            h: rect.h - n - s,
        }
    } else {
        rect
    }
}

/// The block whose part the ray `origin + t * dir` meets first, with the
/// distance along it. `None` when it reaches the sky or the open ground.
pub fn pick(parts: &[Part], origin: Vec3, dir: Vec3) -> Option<(usize, f32)> {
    parts
        .iter()
        .filter_map(|p| p.hit(origin, dir).map(|t| (p.block, t)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// A well-mixed number from two, for choices that must look random but
/// repeat from frame to frame.
pub fn hash(a: usize, b: usize) -> u32 {
    let mut h = (a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (b as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    (h >> 32) as u32
}

pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale_v(a: Vec3, s: f32) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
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

/// Where a block stands: its footprint, the height of its floor, and its own
/// height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volume {
    pub rect: Rect,
    pub z: f32,
    pub height: f32,
}

impl Volume {
    pub fn of(b: &Block) -> Volume {
        Volume {
            rect: b.rect,
            z: b.z,
            height: b.height,
        }
    }

    fn top(&self) -> f32 {
        self.z + self.height
    }

    fn lerp(a: Volume, b: Volume, t: f32) -> Volume {
        let l = |x: f32, y: f32| x + (y - x) * t;
        Volume {
            rect: Rect {
                x: l(a.rect.x, b.rect.x),
                y: l(a.rect.y, b.rect.y),
                w: l(a.rect.w, b.rect.w),
                h: l(a.rect.h, b.rect.h),
            },
            z: l(a.z, b.z),
            height: l(a.height, b.height),
        }
    }
}

/// A map of the ground taking rect `from` onto rect `to`, stretching each
/// axis on its own.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    from: Rect,
    to: Rect,
}

impl Stretch {
    fn apply(&self, r: Rect) -> Rect {
        let (sx, sy) = (self.to.w / self.from.w, self.to.h / self.from.h);
        Rect {
            x: self.to.x + (r.x - self.from.x) * sx,
            y: self.to.y + (r.y - self.from.y) * sy,
            w: r.w * sx,
            h: r.h * sy,
        }
    }

    fn inverse(self) -> Stretch {
        Stretch {
            from: self.to,
            to: self.from,
        }
    }
}

/// The move from one city to the next when the view root changes. Blocks in
/// both cities slide from the old volume to the new; blocks only in the old
/// one stretch with the folder taking over the view and sink to the ground;
/// blocks only in the new one rise out of it.
pub struct Morph {
    /// The new city's blocks, then the old blocks that leave.
    blocks: Vec<Block>,
    from: Vec<(Volume, Rgb)>,
    to: Vec<(Volume, Rgb)>,
    /// Each part with `min` and `size` as shares of its block's volume.
    parts: Vec<Part>,
}

impl Morph {
    pub fn new(
        tree: &Tree,
        world: Rect,
        old: (NodeId, &[Block], &[Part]),
        new: (NodeId, &[Block], &[Part]),
    ) -> Morph {
        let (old_root, old_blocks, old_parts) = old;
        let (new_root, new_blocks, new_parts) = new;
        let find = |blocks: &[Block], id: NodeId| {
            tree.ancestors(id)
                .find_map(|a| blocks.iter().find(|b| b.item == Item::Node(a)))
                .map(|b| b.rect)
        };
        let shown = |r: &Rect| r.w > 0.0 && r.h > 0.0;
        let into = if new_root != old_root && tree.is_within(new_root, old_root) {
            find(old_blocks, new_root)
                .filter(shown)
                .map(|from| Stretch { from, to: world })
        } else if new_root != old_root && tree.is_within(old_root, new_root) {
            find(new_blocks, old_root)
                .filter(shown)
                .map(|to| Stretch { from: world, to })
        } else {
            None
        }
        .unwrap_or(Stretch {
            from: world,
            to: world,
        });

        let index: std::collections::HashMap<Item, usize> = new_blocks
            .iter()
            .enumerate()
            .map(|(i, b)| (b.item, i))
            .collect();
        let matched: std::collections::HashMap<Item, usize> = old_blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| index.contains_key(&b.item))
            .map(|(k, b)| (b.item, k))
            .collect();

        let mut blocks: Vec<Block> = new_blocks.to_vec();
        let mut from: Vec<(Volume, Rgb)> = Vec::with_capacity(new_blocks.len());
        let mut to: Vec<(Volume, Rgb)> = Vec::with_capacity(new_blocks.len());
        for_each_with_parent(new_blocks, |i, parent| {
            let b = &new_blocks[i];
            to.push((Volume::of(b), b.fill));
            from.push(match matched.get(&b.item) {
                Some(&k) => (Volume::of(&old_blocks[k]), old_blocks[k].fill),
                None => (
                    Volume {
                        rect: into.inverse().apply(b.rect),
                        z: parent.map_or(0.0, |p| from[p].0.top()),
                        height: 0.0,
                    },
                    b.fill,
                ),
            });
        });

        // Where each old block went in `blocks`.
        let mut slot = vec![0; old_blocks.len()];
        for_each_with_parent(old_blocks, |k, parent| {
            let b = &old_blocks[k];
            if let Some(&i) = index.get(&b.item) {
                slot[k] = i;
                return;
            }
            slot[k] = blocks.len();
            from.push((Volume::of(b), b.fill));
            to.push((
                Volume {
                    rect: into.apply(b.rect),
                    z: parent.map_or(0.0, |p| to[slot[p]].0.top()),
                    height: 0.0,
                },
                b.fill,
            ));
            blocks.push(Block {
                end: blocks.len() + 1,
                ..b.clone()
            });
        });

        let unit = |p: &Part, v: Volume, block: usize| {
            let share = |x: f32, lo: f32, len: f32| if len > 0.0 { (x - lo) / len } else { 0.0 };
            let lo = [v.rect.x, v.rect.y, v.z];
            let len = [v.rect.w, v.rect.h, v.height];
            Part {
                min: std::array::from_fn(|a| share(p.min[a], lo[a], len[a])),
                size: std::array::from_fn(|a| share(p.size[a], 0.0, len[a])),
                material: p.material,
                block,
            }
        };
        let mut parts: Vec<Part> = new_parts
            .iter()
            .map(|p| unit(p, to[p.block].0, p.block))
            .collect();
        parts.extend(
            old_parts
                .iter()
                .filter(|p| !index.contains_key(&old_blocks[p.block].item))
                .map(|p| unit(p, from[slot[p.block]].0, slot[p.block])),
        );
        Morph {
            blocks,
            from,
            to,
            parts,
        }
    }

    /// The city `t` of the way through the move, from 0 to 1.
    pub fn at(&self, t: f32) -> (Vec<Block>, Vec<Part>) {
        let volumes: Vec<Volume> = self
            .from
            .iter()
            .zip(&self.to)
            .map(|(a, b)| Volume::lerp(a.0, b.0, t))
            .collect();
        let blocks = self
            .blocks
            .iter()
            .zip(&volumes)
            .zip(self.from.iter().zip(&self.to))
            .map(|((b, v), ((_, f0), (_, f1)))| Block {
                rect: v.rect,
                z: v.z,
                height: v.height,
                fill: std::array::from_fn(|c| {
                    (f0[c] as f32 + (f1[c] as f32 - f0[c] as f32) * t).round() as u8
                }),
                ..b.clone()
            })
            .collect();
        let parts = self
            .parts
            .iter()
            .map(|p| {
                let v = volumes[p.block];
                let lo = [v.rect.x, v.rect.y, v.z];
                let len = [v.rect.w, v.rect.h, v.height];
                Part {
                    min: std::array::from_fn(|a| lo[a] + p.min[a] * len[a]),
                    size: std::array::from_fn(|a| p.size[a] * len[a]),
                    ..*p
                }
            })
            .collect();
        (blocks, parts)
    }
}

/// Calls `f` with each block's index and the index of the platform it stands
/// on, parents before children.
fn for_each_with_parent(blocks: &[Block], mut f: impl FnMut(usize, Option<usize>)) {
    let mut stack: Vec<usize> = Vec::new();
    for i in 0..blocks.len() {
        while stack.last().is_some_and(|&p| blocks[p].end <= i) {
            stack.pop();
        }
        f(i, stack.last().copied());
        stack.push(i);
    }
}

/// Slow out, fast through the middle, slow in.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}
