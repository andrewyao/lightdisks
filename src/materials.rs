//! Tileable surface materials for the city, after a street of weathered
//! town houses: brick, plaster, stucco, stone, setts, flags, granite,
//! asphalt, painted boards, rusting iron and window glass. How much of the
//! world one tile covers is set in city.wgsl's `tile_metres`. Each is drawn from noise as a height field and a colour,
//! then turned into the usual maps: colour, normal, roughness and ambient
//! occlusion. The app makes them at start; `examples/materials.rs` writes
//! them out as images.

use rayon::prelude::*;

/// Width and height of every map, in texels.
pub const SIZE: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Brick,
    Plaster,
    Stucco,
    Stone,
    Cobble,
    Slab,
    Granite,
    Asphalt,
    Wood,
    Iron,
    Glass,
}

impl Material {
    /// In the order of the shader's texture array layers.
    pub const ALL: [Material; 11] = [
        Material::Brick,
        Material::Plaster,
        Material::Stucco,
        Material::Stone,
        Material::Cobble,
        Material::Slab,
        Material::Granite,
        Material::Asphalt,
        Material::Wood,
        Material::Iron,
        Material::Glass,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Material::Brick => "brick",
            Material::Plaster => "plaster",
            Material::Stucco => "stucco",
            Material::Stone => "stone",
            Material::Cobble => "cobble",
            Material::Slab => "slab",
            Material::Granite => "granite",
            Material::Asphalt => "asphalt",
            Material::Wood => "wood",
            Material::Iron => "iron",
            Material::Glass => "glass",
        }
    }

    /// How steep the height field's slopes are drawn in the normal map.
    fn relief(self) -> f32 {
        match self {
            Material::Brick => 5.0,
            Material::Plaster => 3.0,
            Material::Stucco => 1.2,
            Material::Stone => 4.0,
            Material::Cobble => 5.0,
            Material::Slab => 4.0,
            Material::Granite => 2.0,
            Material::Asphalt => 2.5,
            Material::Wood => 4.0,
            Material::Iron => 3.0,
            Material::Glass => 1.0,
        }
    }
}

/// One material's maps, row by row from the top, each `SIZE` square.
pub struct Maps {
    /// sRGB.
    pub color: Vec<[u8; 3]>,
    /// Tangent space, +y toward the top of the image.
    pub normal: Vec<[u8; 3]>,
    pub roughness: Vec<u8>,
    pub ao: Vec<u8>,
}

/// A texel before its normal and occlusion are worked out.
#[derive(Clone, Copy)]
struct Texel {
    height: f32,
    color: [f32; 3],
    rough: f32,
}

pub fn generate(material: Material) -> Maps {
    let texels: Vec<Texel> = (0..SIZE * SIZE)
        .into_par_iter()
        .map(|i| {
            let u = ((i % SIZE) as f32 + 0.5) / SIZE as f32;
            let v = ((i / SIZE) as f32 + 0.5) / SIZE as f32;
            match material {
                Material::Brick => brick(u, v),
                Material::Plaster => plaster(u, v),
                Material::Stucco => stucco(u, v),
                Material::Stone => stone(u, v),
                Material::Cobble => cobble(u, v),
                Material::Slab => slab(u, v),
                Material::Granite => granite(u, v),
                Material::Asphalt => asphalt(u, v),
                Material::Wood => wood(u, v),
                Material::Iron => iron(u, v),
                Material::Glass => glass(u, v),
            }
        })
        .collect();
    let height: Vec<f32> = texels.iter().map(|t| t.height).collect();
    let at = |x: isize, y: isize| {
        let n = SIZE as isize;
        height[(y.rem_euclid(n) * n + x.rem_euclid(n)) as usize]
    };
    let relief = material.relief();
    let normal = (0..SIZE * SIZE)
        .into_par_iter()
        .map(|i| {
            let (x, y) = ((i % SIZE) as isize, (i / SIZE) as isize);
            // Heights are in tile widths; a texel is 1 / SIZE of one.
            let dx = (at(x + 1, y) - at(x - 1, y)) * SIZE as f32 * 0.5;
            let dy = (at(x, y + 1) - at(x, y - 1)) * SIZE as f32 * 0.5;
            // Rows run down the image, the normal's y up it.
            let n = normalize([-dx * relief, dy * relief, 1.0]);
            n.map(|c| ((c * 0.5 + 0.5) * 255.0).round() as u8)
        })
        .collect();
    // Occlusion: how far a texel sits below the ground around it.
    let near = blur(&height, 3);
    let wide = blur(&near, 10);
    let ao = (0..SIZE * SIZE)
        .map(|i| {
            let depth =
                (near[i] - height[i]).max(0.0) * 140.0 + (wide[i] - height[i]).max(0.0) * 60.0;
            to_byte((1.0 - depth).clamp(0.25, 1.0))
        })
        .collect();
    Maps {
        color: texels.iter().map(|t| t.color.map(to_byte)).collect(),
        normal,
        roughness: texels.iter().map(|t| to_byte(t.rough)).collect(),
        ao,
    }
}

// ---------------------------------------------------------------- materials

/// Old red brick in running bond, some burnt dark, in sandy mortar.
fn brick(u: f32, v: f32) -> Texel {
    let b = bond(u, v, 18, 5, 0.5, 0.0055);
    let mortar = mortar(u, v);
    if b.edge <= 0.0 {
        return mortar;
    }
    let r = hash(b.id, 11);
    let burnt = hash(b.id, 12) < 0.18;
    let mut col = if burnt {
        mix3([0.30, 0.22, 0.20], [0.42, 0.27, 0.21], hash(b.id, 13))
    } else {
        mix3([0.62, 0.30, 0.19], [0.76, 0.42, 0.27], r)
    };
    // Soot and fired-clay mottling across each brick, and fine speckle.
    let mottle = fbm(u, v, 12, 4, 21);
    col = scale3(col, 0.82 + 0.36 * mottle);
    let speck = value(u, v, 160, 22);
    col = mix3(col, [0.25, 0.20, 0.18], smooth(0.72, 0.9, speck) * 0.5);
    col = mix3(
        col,
        [0.80, 0.70, 0.58],
        smooth(0.8, 0.95, value(u, v, 96, 23)) * 0.25,
    );
    // Worn arrises: a bevel into the mortar, broken up by chips.
    let chip = fbm(u, v, 48, 3, 24);
    let bevel = smooth(0.0, 0.012 + 0.01 * chip, b.edge);
    let pits = (value(u, v, 128, 25) - 0.5) * 0.0012 + (mottle - 0.5) * 0.0015;
    Texel {
        height: 0.004 * bevel + pits,
        color: col,
        rough: 0.82 + 0.1 * speck,
    }
}

/// Sandy lime mortar, a little sunk behind the bricks.
fn mortar(u: f32, v: f32) -> Texel {
    let grain = value(u, v, 200, 31);
    Texel {
        height: -0.001 + grain * 0.0006,
        color: scale3([0.60, 0.56, 0.50], 0.82 + 0.3 * grain),
        rough: 0.95,
    }
}

/// Ochre lime plaster gone patchy and grey with damp, peeling away in
/// places to the brick beneath, and crazed with cracks.
fn plaster(u: f32, v: f32) -> Texel {
    let patches = fbm(u, v, 3, 5, 41);
    let mut col = mix3(
        [0.80, 0.63, 0.36],
        [0.64, 0.58, 0.50],
        smooth(0.35, 0.7, patches),
    );
    // Darker damp runs down from sills and ledges.
    let runs = fbm2(u, v, [28, 2], 3, 42);
    col = scale3(col, 1.0 - 0.25 * smooth(0.55, 0.8, runs));
    let dirt = fbm(u, v, 8, 4, 43);
    col = scale3(col, 0.82 + 0.3 * dirt);
    col = mix3(
        col,
        [0.95, 0.90, 0.80],
        smooth(0.75, 0.95, value(u, v, 64, 44)) * 0.15,
    );
    let grain = fbm(u, v, 64, 3, 45);
    let mut height = 0.0025 + (grain - 0.5) * 0.0012 + (dirt - 0.5) * 0.002;
    let mut rough = 0.9;

    // Cracks: the thin valleys of a ridged noise.
    let crack = (fbm(u, v, 6, 4, 46) - 0.5).abs();
    let crack = 1.0 - smooth(0.0, 0.012, crack);
    let crack = crack * smooth(0.45, 0.65, fbm(u, v, 4, 2, 47));
    col = scale3(col, 1.0 - 0.55 * crack);
    height -= crack * 0.0015;

    // Where the plaster has fallen away, brick shows.
    let peel = fbm(u, v, 4, 5, 48);
    let lost = smooth(0.655, 0.665, peel);
    if lost > 0.0 {
        // The plaster's tile spans three of the brick's.
        let under = brick((u * 3.0).fract(), (v * 3.0).fract());
        col = mix3(col, scale3(under.color, 0.85), lost);
        height = height * (1.0 - lost) + (under.height - 0.002) * lost;
        rough = rough * (1.0 - lost) + under.rough * lost;
    }
    // A pale, broken rim where it lets go.
    let rim = smooth(0.63, 0.655, peel) * (1.0 - lost);
    col = mix3(col, [0.88, 0.84, 0.74], rim * 0.6);
    Texel {
        height,
        color: col,
        rough,
    }
}

/// Grey cement render, roughcast, streaked with grime and patched.
fn stucco(u: f32, v: f32) -> Texel {
    let tone = fbm(u, v, 4, 5, 61);
    let mut col = mix3([0.47, 0.46, 0.43], [0.62, 0.59, 0.53], tone);
    let streak = fbm2(u, v, [40, 3], 4, 62);
    col = scale3(col, 1.0 - 0.3 * smooth(0.5, 0.8, streak));
    // Patches of newer, paler render with crisp edges.
    let patch = smooth(0.66, 0.67, fbm(u, v, 3, 3, 63));
    col = mix3(col, [0.66, 0.64, 0.60], patch * 0.7);
    let cast = fbm(u, v, 96, 2, 64);
    col = scale3(col, 0.88 + 0.24 * cast);
    let crack = 1.0 - smooth(0.0, 0.01, (fbm(u, v, 5, 4, 65) - 0.5).abs());
    let crack = crack * smooth(0.5, 0.7, fbm(u, v, 3, 2, 66));
    col = scale3(col, 1.0 - 0.6 * crack);
    Texel {
        height: (cast - 0.5) * 0.002 + patch * 0.0008 - crack * 0.0015,
        color: col,
        rough: 0.88 + 0.08 * cast,
    }
}

/// Dressed sandstone blocks in courses, soot gathered under each.
fn stone(u: f32, v: f32) -> Texel {
    let b = bond(u, v, 4, 3, 0.5, 0.004);
    if b.edge <= 0.0 {
        let m = mortar(u, v);
        return Texel {
            color: scale3(m.color, 0.85),
            ..m
        };
    }
    let r = hash(b.id, 71);
    let mut col = mix3([0.70, 0.62, 0.48], [0.80, 0.72, 0.58], r);
    col = mix3(col, [0.58, 0.55, 0.50], hash(b.id, 72) * 0.5);
    let grain = fbm(u, v, 24, 5, 73);
    col = scale3(col, 0.84 + 0.3 * grain);
    // Rain leaves the tops clean and soot settles toward each block's foot.
    col = scale3(
        col,
        1.0 - 0.35 * smooth(0.4, 1.0, b.at[1]) * fbm(u, v, 16, 2, 74),
    );
    let tool = (value(u, v, 256, 75) - 0.5) * 0.0008;
    let bevel = smooth(0.0, 0.02, b.edge);
    Texel {
        height: 0.006 * bevel + (grain - 0.5) * 0.002 + tool,
        color: col,
        rough: 0.8 + 0.1 * grain,
    }
}

/// Granite setts laid in rows, crowned and worn, wet from rain, in muddy
/// joints.
fn cobble(u: f32, v: f32) -> Texel {
    let b = bond(u, v, 11, 9, 0.5, 0.005);
    // Each sett a little smaller or larger than the next.
    let edge = b.edge - 0.004 * hash(b.id, 86);
    let dome = smooth(-0.002, 0.025, edge);
    let mud = fbm(u, v, 32, 3, 82);
    if dome <= 0.0 {
        return Texel {
            height: -0.002 + mud * 0.0005,
            color: scale3([0.28, 0.26, 0.22], 0.8 + 0.4 * mud),
            rough: 0.25,
        };
    }
    let r = hash(b.id, 83);
    let mut col = mix3([0.40, 0.39, 0.37], [0.55, 0.51, 0.46], r);
    col = mix3(col, [0.36, 0.38, 0.42], hash(b.id, 84) * 0.6);
    let grain = fbm(u, v, 48, 4, 85);
    col = scale3(col, 0.78 + 0.4 * grain);
    col = mix3(
        col,
        [0.15, 0.14, 0.13],
        smooth(0.7, 0.9, value(u, v, 220, 87)) * 0.5,
    );
    col = scale3(col, 0.8 + 0.2 * dome);
    Texel {
        height: 0.006 * dome.sqrt() + (grain - 0.5) * 0.0012,
        color: col,
        rough: 0.5 + 0.2 * grain,
    }
}

/// Large square paving flags, stained and gritty.
fn slab(u: f32, v: f32) -> Texel {
    let b = bond(u, v, 3, 3, 0.0, 0.006);
    if b.edge <= 0.0 {
        let m = mortar(u, v);
        return Texel {
            color: scale3(m.color, 0.55),
            ..m
        };
    }
    let mut col = mix3([0.52, 0.49, 0.45], [0.62, 0.59, 0.54], hash(b.id, 91));
    let stain = fbm(u, v, 6, 5, 92);
    col = scale3(col, 0.75 + 0.45 * stain);
    let grit = value(u, v, 256, 93);
    col = mix3(col, [0.30, 0.28, 0.26], smooth(0.75, 0.95, grit) * 0.5);
    col = mix3(
        col,
        [0.78, 0.76, 0.72],
        smooth(0.85, 0.98, value(u, v, 180, 94)) * 0.4,
    );
    let bevel = smooth(0.0, 0.006, b.edge);
    // Each flag sits a touch proud or sunk of its neighbours.
    let set = (hash(b.id, 95) - 0.5) * 0.0015;
    Texel {
        height: 0.003 * bevel + set + (grit - 0.5) * 0.0006,
        color: col,
        rough: 0.75 + 0.15 * stain,
    }
}

/// Polished grey granite, flecked black, white and pink.
fn granite(u: f32, v: f32) -> Texel {
    let base = fbm(u, v, 8, 3, 101);
    let mut col = scale3([0.58, 0.57, 0.56], 0.9 + 0.2 * base);
    let black = value(u, v, 170, 102);
    let white = value(u, v, 150, 103);
    let pink = value(u, v, 120, 104);
    col = mix3(col, [0.12, 0.12, 0.13], smooth(0.66, 0.74, black) * 0.8);
    col = mix3(col, [0.86, 0.85, 0.83], smooth(0.72, 0.8, white) * 0.8);
    col = mix3(col, [0.66, 0.52, 0.48], smooth(0.8, 0.86, pink) * 0.7);
    Texel {
        height: (black - 0.5) * 0.0003 + (white - 0.5) * 0.0002,
        color: col,
        rough: 0.35 + 0.2 * black,
    }
}

/// Worn asphalt: dark binder holding pale aggregate.
fn asphalt(u: f32, v: f32) -> Texel {
    let (f1, f2, id) = worley(u, v, 90, 111);
    let stone = smooth(0.08, 0.3, (f2 - f1) * 90.0) * step(0.35, hash(id, 112));
    let wear = fbm(u, v, 5, 4, 113);
    let binder = scale3([0.12, 0.12, 0.13], 0.8 + 0.4 * wear);
    let chip = scale3([0.42, 0.41, 0.40], 0.6 + 0.6 * hash(id, 114));
    let col = mix3(binder, chip, stone * (0.4 + 0.6 * wear));
    let fine = value(u, v, 256, 115);
    Texel {
        height: stone * 0.0012 + (fine - 0.5) * 0.0005,
        color: scale3(col, 0.9 + 0.2 * fine),
        rough: 0.85 - 0.25 * stone * wear,
    }
}

/// Upright boards painted green, the paint flaking to grey wood.
fn wood(u: f32, v: f32) -> Texel {
    const BOARDS: f32 = 7.0;
    let x = u * BOARDS;
    let board = x.floor() as u32;
    let fx = x.fract();
    let gap = 1.0 - smooth(0.0, 0.04, fx.min(1.0 - fx));
    // Grain runs along the boards.
    let grain = fbm2(u + hash(board, 121) * 0.3, v, [56, 3], 4, 122);
    let rings = ((grain * 40.0).sin() * 0.5 + 0.5) * 0.3;
    let bare = mix3([0.46, 0.42, 0.36], [0.58, 0.54, 0.47], grain);
    let bare = scale3(bare, 0.85 + rings);
    let paint = scale3(
        mix3([0.19, 0.27, 0.20], [0.24, 0.33, 0.25], hash(board, 123)),
        0.85 + 0.25 * grain,
    );
    // Flaking follows the grain: stretched noise thresholded.
    let flake = fbm2(u, v, [24, 6], 4, 124);
    let lost = smooth(0.6, 0.63, flake + 0.1 * (rings - 0.15));
    let mut col = mix3(paint, bare, lost);
    col = scale3(col, 1.0 - 0.8 * gap);
    Texel {
        height: -0.003 * gap - 0.0006 * lost + (grain - 0.5) * 0.0006 * lost,
        color: col,
        rough: 0.55 + 0.35 * lost + 0.1 * gap,
    }
}

/// Steel plate rusting through: orange-brown scale over dark metal.
fn iron(u: f32, v: f32) -> Texel {
    let rust = fbm(u, v, 4, 6, 131);
    let spots = fbm(u, v, 24, 3, 132);
    let amount = smooth(0.38, 0.6, rust * 0.7 + spots * 0.3);
    let steel = scale3([0.20, 0.21, 0.22], 0.85 + 0.3 * spots);
    let scale = mix3(
        [0.30, 0.13, 0.06],
        [0.55, 0.28, 0.10],
        fbm(u, v, 16, 4, 133),
    );
    let scale = mix3(
        scale,
        [0.16, 0.08, 0.05],
        smooth(0.6, 0.85, value(u, v, 128, 134)) * 0.7,
    );
    let pits = value(u, v, 200, 135);
    Texel {
        height: amount * 0.0015 + (pits - 0.5) * 0.0008 * amount,
        color: mix3(steel, scale, amount),
        rough: 0.45 + 0.45 * amount,
    }
}

/// Old window glass: faintly rippled, filmed with grime and dried rain
/// runs that dull its reflection.
fn glass(u: f32, v: f32) -> Texel {
    let ripple = fbm2(u, v, [2, 6], 3, 141);
    let grime = fbm(u, v, 6, 4, 142);
    let runs = fbm2(u, v, [48, 3], 3, 143);
    let dirt = smooth(0.5, 0.8, grime) * 0.6 + smooth(0.7, 0.9, runs) * 0.15;
    Texel {
        height: ripple * 0.0007,
        color: mix3([0.05, 0.07, 0.075], [0.30, 0.28, 0.24], dirt),
        rough: 0.04 + 0.6 * dirt,
    }
}

// ---------------------------------------------------------------- patterns

struct Bond {
    /// Distance inside the unit from its nearest joint, in tile widths; 0
    /// or less in the joint.
    edge: f32,
    id: u32,
    /// Position within the unit, 0 to 1 each way, from the top left.
    at: [f32; 2],
}

/// A bond of `cols` units across and `rows` courses down a tile, every
/// other course shifted `shift` of a unit, with joints `joint` wide.
fn bond(u: f32, v: f32, rows: u32, cols: u32, shift: f32, joint: f32) -> Bond {
    let row = (v * rows as f32).floor();
    let x = u * cols as f32 + shift * (row as u32 % 2) as f32;
    let col = x.floor() as u32 % cols;
    let fx = x.fract();
    let fy = (v * rows as f32).fract();
    // A wobble along the joints, as laid by hand.
    let wob = (fbm(u, v, 24, 2, 5) - 0.5) * 0.004;
    let dx = fx.min(1.0 - fx) / cols as f32;
    let dy = fy.min(1.0 - fy) / rows as f32;
    Bond {
        edge: dx.min(dy) - joint * 0.5 + wob,
        id: row as u32 * cols + col,
        at: [fx, fy],
    }
}

/// Distances to the nearest and second-nearest of a jittered grid of
/// `cells` points across the tile, wrapping, and the nearest one's id.
fn worley(u: f32, v: f32, cells: i32, seed: u32) -> (f32, f32, u32) {
    let (px, py) = (u * cells as f32, v * cells as f32);
    let (cx, cy) = (px.floor() as i32, py.floor() as i32);
    let (mut f1, mut f2, mut id) = (f32::MAX, f32::MAX, 0);
    for oy in -1..=1 {
        for ox in -1..=1 {
            let (gx, gy) = (cx + ox, cy + oy);
            let (wx, wy) = (gx.rem_euclid(cells), gy.rem_euclid(cells));
            let cell = (wy * cells + wx) as u32;
            let jx = 0.15 + 0.7 * hash(cell, seed);
            let jy = 0.15 + 0.7 * hash(cell, seed + 1);
            let d = ((gx as f32 + jx - px).powi(2) + (gy as f32 + jy - py).powi(2)).sqrt()
                / cells as f32;
            if d < f1 {
                (f2, f1, id) = (f1, d, cell);
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    (f1, f2, id)
}

// ---------------------------------------------------------------- noise

fn hash(n: u32, seed: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9e37_79b9) ^ seed.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x as f32 / u32::MAX as f32
}

/// Value noise with `freq` lattice cells across the tile each way, so it
/// wraps at the tile's edges.
fn value(u: f32, v: f32, freq: i32, seed: u32) -> f32 {
    value2(u, v, [freq, freq], seed)
}

fn value2(u: f32, v: f32, freq: [i32; 2], seed: u32) -> f32 {
    let (x, y) = (u * freq[0] as f32, v * freq[1] as f32);
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - ix as f32, y - iy as f32);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |dx: i32, dy: i32| {
        let cx = (ix + dx).rem_euclid(freq[0]) as u32;
        let cy = (iy + dy).rem_euclid(freq[1]) as u32;
        hash(cy.wrapping_mul(7919) ^ cx.wrapping_mul(104_729), seed)
    };
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * sx;
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * sx;
    top + (bottom - top) * sy
}

/// Octaves of value noise from `freq` up, each twice as fine and half as
/// strong, normalised to 0..1.
fn fbm(u: f32, v: f32, freq: i32, octaves: u32, seed: u32) -> f32 {
    fbm2(u, v, [freq, freq], octaves, seed)
}

fn fbm2(u: f32, v: f32, freq: [i32; 2], octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut weight, mut amp) = (0.0, 0.0, 1.0);
    for o in 0..octaves {
        let f = [freq[0] << o, freq[1] << o];
        sum += value2(u, v, f, seed + o * 1013) * amp;
        weight += amp;
        amp *= 0.5;
    }
    sum / weight
}

// ---------------------------------------------------------------- helpers

/// Box blur of a `SIZE` square field, wrapping, `radius` texels each way.
fn blur(field: &[f32], radius: isize) -> Vec<f32> {
    let n = SIZE as isize;
    let pass = |src: &[f32], horizontal: bool| -> Vec<f32> {
        (0..SIZE * SIZE)
            .into_par_iter()
            .map(|i| {
                let (x, y) = ((i % SIZE) as isize, (i / SIZE) as isize);
                let mut sum = 0.0;
                for d in -radius..=radius {
                    let (sx, sy) = if horizontal { (x + d, y) } else { (x, y + d) };
                    sum += src[(sy.rem_euclid(n) * n + sx.rem_euclid(n)) as usize];
                }
                sum / (2 * radius + 1) as f32
            })
            .collect()
    };
    pass(&pass(field, true), false)
}

fn step(edge: f32, x: f32) -> f32 {
    if x >= edge { 1.0 } else { 0.0 }
}

fn smooth(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn scale3(a: [f32; 3], k: f32) -> [f32; 3] {
    a.map(|c| c * k)
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|c| c / l)
}

fn to_byte(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Every material's maps packed for the GPU, layer by layer and each
/// layer's mip levels from full size down: sRGB colour with occlusion in
/// alpha, and the normal's x and y with roughness in blue.
pub fn packed() -> (Vec<u8>, Vec<u8>) {
    let maps: Vec<Maps> = Material::ALL.par_iter().map(|&m| generate(m)).collect();
    let (mut color, mut detail) = (Vec::new(), Vec::new());
    for m in &maps {
        let c: Vec<[u8; 4]> = (0..SIZE * SIZE)
            .map(|i| [m.color[i][0], m.color[i][1], m.color[i][2], m.ao[i]])
            .collect();
        let d: Vec<[u8; 4]> = (0..SIZE * SIZE)
            .map(|i| [m.normal[i][0], m.normal[i][1], m.roughness[i], 255])
            .collect();
        for level in mips(c) {
            color.extend(level.concat());
        }
        for level in mips(d) {
            detail.extend(level.concat());
        }
    }
    (color, detail)
}

/// Mip levels this many: down to a single texel.
pub const MIPS: u32 = SIZE.ilog2() + 1;

/// `level0` and each halving of it by averaging 2×2 texels.
fn mips(level0: Vec<[u8; 4]>) -> Vec<Vec<[u8; 4]>> {
    let mut levels = vec![level0];
    let mut size = SIZE;
    while size > 1 {
        let src = levels.last().unwrap();
        let half = size / 2;
        let next = (0..half * half)
            .map(|i| {
                let (x, y) = (i % half * 2, i / half * 2);
                let at = |dx: usize, dy: usize| src[(y + dy) * size + x + dx];
                [0, 1, 2, 3].map(|c| {
                    let sum: u32 = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)]
                        .iter()
                        .map(|t| t[c] as u32)
                        .sum();
                    ((sum + 2) / 4) as u8
                })
            })
            .collect();
        levels.push(next);
        size = half;
    }
    levels
}
