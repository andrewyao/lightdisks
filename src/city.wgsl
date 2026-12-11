// The city at dusk: sky, ground and buildings, lit by a low sun, written to a
// linear HDR target that post.wgsl tonemaps.

@group(1) @binding(0) var shadow_map: texture_depth_2d;
@group(1) @binding(1) var shadow_sampler: sampler_comparison;
// See `StreetMap`: distance to the kerb over the street's width, the
// street's width over the widest, junction, zebra crossing.
@group(1) @binding(2) var street_map: texture_2d<f32>;
@group(1) @binding(3) var street_sampler: sampler;
// Open sky seen from each pixel; see ssao.wgsl.
@group(1) @binding(4) var ao_map: texture_2d<f32>;
// The materials of materials.rs, a layer each: colour with occlusion in
// alpha, and the normal's x and y with roughness in blue.
@group(1) @binding(5) var skin_color: texture_2d_array<f32>;
@group(1) @binding(6) var skin_detail: texture_2d_array<f32>;
@group(1) @binding(7) var skin_sampler: sampler;

const GROUND: u32 = 7u;
const EQUIPMENT: u32 = 8u;
const MAST: u32 = 9u;
// Set in an instance's material when the part stands on its block's floor,
// so its walls start at the street.
const AT_STREET: u32 = 16u;
const NO_BLOCK: u32 = 0xffffffffu;

// Layers of the skin arrays, in the order of `Material::ALL`.
const BRICK: u32 = 0u;
const PLASTER: u32 = 1u;
const STUCCO: u32 = 2u;
const STONE: u32 = 3u;
const COBBLE: u32 = 4u;
const SLAB: u32 = 5u;
const GRANITE: u32 = 6u;
const ASPHALT: u32 = 7u;
const WOOD: u32 = 8u;
const IRON: u32 = 9u;
const GLASS: u32 = 10u;
const FLAT: vec3<f32> = vec3<f32>(0.0, 0.0, 1.0);

const SUN_COLOR: vec3<f32> = vec3<f32>(1.0, 0.58, 0.30);
const SUN_POWER: f32 = 3.2;
const WARM_WINDOW: vec3<f32> = vec3<f32>(1.0, 0.62, 0.28);
const COOL_WINDOW: vec3<f32> = vec3<f32>(0.75, 0.86, 1.0);

// ---------------------------------------------------------------- noise

fn pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

fn rand2(a: u32, b: u32) -> f32 {
    return f32(pcg(a ^ pcg(b))) / 4294967295.0;
}

fn rand3(a: u32, b: u32, c: u32) -> f32 {
    return f32(pcg(a ^ pcg(b ^ pcg(c)))) / 4294967295.0;
}

fn cell_rand(block: u32, face: u32, cell: vec2<f32>) -> f32 {
    let c = vec2<u32>(max(cell, vec2<f32>(0.0)));
    return rand3(block * 7u + face, c.x * 131u, c.y);
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let ix = vec2<u32>(vec2<i32>(i) + vec2<i32>(4096));
    let a = rand2(ix.x, ix.y);
    let b = rand2(ix.x + 1u, ix.y);
    let c = rand2(ix.x, ix.y + 1u);
    let d = rand2(ix.x + 1u, ix.y + 1u);
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// ---------------------------------------------------------------- sky

fn sky(dir: vec3<f32>) -> vec3<f32> {
    let sun = frame.sun.xyz;
    let h = dir.z;
    let horizon = vec3<f32>(1.25, 0.56, 0.24);
    let band = vec3<f32>(0.62, 0.36, 0.46);
    let zenith = vec3<f32>(0.07, 0.10, 0.26);
    var col = mix(horizon, band, smoothstep(0.0, 0.16, h));
    col = mix(col, zenith, smoothstep(0.08, 0.7, h));
    // Brighter and warmer toward the sun.
    let s = max(dot(dir, sun), 0.0);
    let toward = pow(max(dot(normalize(dir.xy + vec2<f32>(1e-5)), normalize(sun.xy)), 0.0), 3.0);
    col += vec3<f32>(0.9, 0.38, 0.12) * toward * (1.0 - smoothstep(0.0, 0.5, h)) * 0.6;
    col += SUN_COLOR * (pow(s, 12.0) * 0.6 + pow(s, 120.0) * 1.4);
    col += vec3<f32>(14.0, 10.0, 6.0) * smoothstep(0.99955, 0.9998, s);
    // Thin high cloud, lit from beneath.
    if (h > 0.0) {
        let p = dir.xy / (h + 0.08) * 1.6;
        let n = value_noise(p * 1.3) * 0.6 + value_noise(p * 3.1) * 0.4;
        let cloud = smoothstep(0.55, 0.85, n) * smoothstep(0.0, 0.08, h) * (1.0 - smoothstep(0.3, 0.8, h));
        let lit = mix(vec3<f32>(0.35, 0.22, 0.30), vec3<f32>(1.4, 0.65, 0.35), toward * 0.8 + 0.2);
        col = mix(col, lit, cloud * 0.7);
    }
    // Haze below the horizon line.
    if (h < 0.0) {
        col = mix(horizon * 0.55, vec3<f32>(0.10, 0.07, 0.08), smoothstep(0.0, 0.25, -h));
    }
    return col;
}

fn fog(col: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let to = world - frame.eye.xyz;
    let dist = length(to);
    let dir = to / dist;
    let scale = frame.eye.w;
    let amount = 1.0 - exp(-max(dist - 1.5 * scale, 0.0) / (6.0 * scale));
    let a = clamp(amount, 0.0, 1.0);
    // Dimmer near at hand, rising to the sky's own colour at the horizon so
    // ground and sky meet without a seam.
    let haze = sky(normalize(vec3<f32>(dir.xy, 0.0005))) * mix(0.6, 1.0, a * a * a);
    return mix(col, haze, a);
}

// ---------------------------------------------------------------- fullscreen

struct FullOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> FullOut {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    let ndc = uv * 2.0 - 1.0;
    var out: FullOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.ndc = ndc;
    return out;
}

@fragment
fn fs_sky(in: FullOut) -> @location(0) vec4<f32> {
    let dir = normalize(frame.cam_fwd.xyz + frame.cam_right.xyz * in.ndc.x + frame.cam_up.xyz * in.ndc.y);
    return vec4<f32>(sky(dir), 1.0);
}

// ---------------------------------------------------------------- boxes

struct Instance {
    @location(0) min: vec3<f32>,
    @location(1) material: u32,
    @location(2) size: vec3<f32>,
    @location(3) block: u32,
    @location(4) tint: vec3<f32>,
    @location(5) weathering: f32,
};

// Corner of box vertex `vi` (36 per box) in the unit cube, and its face's
// outward normal.
fn cube(vi: u32) -> array<vec3<f32>, 2> {
    let face = vi / 6u;
    let k = vi % 6u;
    var quad = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let uv = quad[k];
    let axis = face / 2u;
    let positive = face % 2u == 0u;
    var p = vec3<f32>(0.0);
    var n = vec3<f32>(0.0);
    let s = select(0.0, 1.0, positive);
    if (axis == 0u) {
        p = vec3<f32>(s, uv.x, uv.y);
        n = vec3<f32>(select(-1.0, 1.0, positive), 0.0, 0.0);
    } else if (axis == 1u) {
        p = vec3<f32>(uv.y, s, uv.x);
        n = vec3<f32>(0.0, select(-1.0, 1.0, positive), 0.0);
    } else {
        p = vec3<f32>(uv.x, uv.y, s);
        n = vec3<f32>(0.0, 0.0, select(-1.0, 1.0, positive));
    }
    return array<vec3<f32>, 2>(p, n);
}

@vertex
fn vs_shadow(@builtin(vertex_index) vi: u32, inst: Instance) -> @builtin(position) vec4<f32> {
    let c = cube(vi);
    let world = inst.min + c[0] * inst.size;
    return frame.sun_view_proj * vec4<f32>(world, 1.0);
}

struct BoxOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) local: vec3<f32>,
    @location(3) @interpolate(flat) size: vec3<f32>,
    @location(4) @interpolate(flat) material: u32,
    @location(5) @interpolate(flat) block: u32,
    @location(6) @interpolate(flat) tint: vec3<f32>,
    @location(7) @interpolate(flat) weathering: f32,
};

@vertex
fn vs_city(@builtin(vertex_index) vi: u32, inst: Instance) -> BoxOut {
    let c = cube(vi);
    let local = c[0] * inst.size;
    let world = inst.min + local;
    var out: BoxOut;
    out.pos = frame.view_proj * vec4<f32>(world, 1.0);
    // Undersides sit on the ground or on the block below, so never show; fold
    // them to a point rather than let them fight those surfaces.
    if (c[1].z < -0.5) {
        out.pos = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    out.world = world;
    out.normal = c[1];
    out.local = local;
    out.size = inst.size;
    out.material = inst.material;
    out.block = inst.block;
    out.tint = inst.tint;
    out.weathering = inst.weathering;
    return out;
}

// ---------------------------------------------------------------- lighting

fn shadow(world: vec3<f32>, n: vec3<f32>) -> f32 {
    let scale = frame.eye.w;
    // Surfaces the low sun grazes change depth fast across one shadow texel,
    // so they need a larger bias, or they shadow themselves in bands.
    let cos_t = clamp(dot(n, frame.sun.xyz), 0.05, 1.0);
    let tan_t = min(sqrt(1.0 - cos_t * cos_t) / cos_t, 12.0);
    let bias = 0.0002 + 0.0009 * tan_t;
    let p = frame.sun_view_proj * vec4<f32>(world + n * scale * 0.0012, 1.0);
    let uv = p.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || p.z > 1.0) {
        return 1.0;
    }
    let texel = 1.0 / vec2<f32>(textureDimensions(shadow_map));
    var lit = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vec2<f32>(f32(x), f32(y)) * texel * 1.2, p.z - bias);
        }
    }
    return lit / 9.0;
}

struct Surface {
    albedo: vec3<f32>,
    emission: vec3<f32>,
    // 0 for matte, toward 1 for glass that mirrors the sky.
    mirror: f32,
    // Shininess of the sun's highlight; 0 for none.
    gloss: f32,
    // The surface's normal in its tangent space: x along the wall or east,
    // y up the wall or north, z out of it.
    bump: vec3<f32>,
};

fn matte(albedo: vec3<f32>) -> Surface {
    return Surface(albedo, vec3<f32>(0.0), 0.0, 0.0, FLAT);
}

// A material's texel: colour darkened in its crevices, normal, roughness.
struct Skin {
    albedo: vec3<f32>,
    bump: vec3<f32>,
    rough: f32,
};

// How many metres one tile of material `layer` spans, so a brick is a
// brick's size beside a storey.
fn tile_metres(layer: u32) -> f32 {
    switch layer {
        // 18 courses of 75 mm.
        case BRICK: { return 1.35; }
        // Three brick tiles under it.
        case PLASTER: { return 4.05; }
        case STUCCO: { return 6.0; }
        // Four courses of 400 mm.
        case STONE: { return 1.6; }
        // Setts about 145 by 120 mm.
        case COBBLE: { return 1.3; }
        // Flags 600 mm square.
        case SLAB: { return 1.8; }
        case GRANITE: { return 1.0; }
        case ASPHALT: { return 1.5; }
        // Boards 150 mm wide.
        case WOOD: { return 1.05; }
        case IRON: { return 2.0; }
        case GLASS: { return 1.5; }
        default: { return 1.0; }
    }
}

// Material `layer` at `uv` in world units, shifted by `seed` so
// neighbouring buildings don't line up. `dx` and `dy` are `uv`'s screen
// derivatives, taken where every pixel still runs together.
fn skin(layer: u32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, seed: u32) -> Skin {
    // A storey is about three metres.
    let tile = tile_metres(layer) * frame.sun.w / 3.0;
    let k = vec2<f32>(1.0, -1.0) / tile;
    let p = uv * k + vec2<f32>(rand2(seed, 91u), floor(rand2(seed, 92u) * 4.0) * 0.25);
    let c = textureSampleGrad(skin_color, skin_sampler, p, layer, dx * k, dy * k);
    let d = textureSampleGrad(skin_detail, skin_sampler, p, layer, dx * k, dy * k);
    let xy = d.xy * 2.0 - 1.0;
    let z = sqrt(max(1.0 - dot(xy, xy), 0.0));
    return Skin(c.rgb * mix(1.0, c.a, 0.7), normalize(vec3<f32>(xy, z)), d.z);
}

fn wall_skin(layer: u32, w: Wall) -> Skin {
    return skin(layer, w.uv, w.dx, w.dy, w.block * 13u + w.face);
}

// A tangent-space `bump` on a box face with normal `n`, in world space: x
// runs along a wall or east, y up a wall or north.
fn bumped(n: vec3<f32>, bump: vec3<f32>) -> vec3<f32> {
    var tangent = vec3<f32>(1.0, 0.0, 0.0);
    var bitangent = vec3<f32>(0.0, 1.0, 0.0);
    if (abs(n.z) < 0.5) {
        tangent = cross(vec3<f32>(0.0, 0.0, 1.0), n);
        bitangent = vec3<f32>(0.0, 0.0, 1.0);
    }
    return normalize(tangent * bump.x + bitangent * bump.y + n * bump.z);
}

// Coverage of the box `lo..hi` at `p`, softened by `aa`, the size of a pixel
// in the same units, so edges don't crawl.
fn rect_mask(p: vec2<f32>, lo: vec2<f32>, hi: vec2<f32>, aa: vec2<f32>) -> f32 {
    let a = smoothstep(lo - aa, lo + aa, p);
    let b = 1.0 - smoothstep(hi - aa, hi + aa, p);
    return a.x * a.y * b.x * b.y;
}

// A wall seen as a grid of window bays. `uv` is the point on the wall in world
// units from its bottom left, `size` the wall's width and height.
struct Wall {
    uv: vec2<f32>,
    size: vec2<f32>,
    // A pixel's size in `uv` units.
    aa: vec2<f32>,
    face: u32,
    block: u32,
    // How `uv` changes to the next pixel across and down the screen.
    dx: vec2<f32>,
    dy: vec2<f32>,
};

struct Grid {
    // Position within the current bay, 0 to 1 each way.
    at: vec2<f32>,
    cell: vec2<f32>,
    // A pixel's size in bay units.
    aa: vec2<f32>,
    // 1 where bays are still large enough on screen to show; 0 where they
    // blur into their average.
    detail: f32,
    // A bay's width and height in world units.
    pitch: vec2<f32>,
};

fn grid(w: Wall, bay: vec2<f32>) -> Grid {
    let count = max(floor(w.size / bay), vec2<f32>(1.0));
    let pitch = w.size / count;
    let p = w.uv / pitch;
    let aa = w.aa / pitch;
    let detail = 1.0 - smoothstep(0.12, 0.35, max(aa.x, aa.y));
    return Grid(fract(p), min(floor(p), count - 1.0), aa, detail, pitch);
}

// Light in a bay's window. Real buildings light up by the floor and in runs
// of neighbouring rooms rather than at random, so each floor has its own
// occupancy and each run of three bays its own chance.
fn lit_window(w: Wall, g: Grid, share: f32, warm: vec3<f32>) -> vec3<f32> {
    let occupancy = rand3(w.block * 5u + 1u, w.face, u32(g.cell.y));
    let run = cell_rand(w.block, w.face + 7u, vec2<f32>(floor(g.cell.x / 3.0), g.cell.y));
    let r = cell_rand(w.block, w.face, g.cell);
    if (run >= occupancy * occupancy * share * 3.0 || r > 0.85) {
        return vec3<f32>(0.0);
    }
    let level = 0.55 + 0.9 * fract(r * 17.3);
    let tint = mix(warm, COOL_WINDOW, step(0.85, fract(r * 41.7)) * 0.6);
    return tint * level * 2.4;
}

// The lit room behind a pane spanning `lo..hi` of its bay: the view ray is
// followed into a box as wide and tall as the pane and nearly as deep, and
// whichever of its walls, floor or ceiling the ray meets is lit by `glow`.
// Some windows have their curtains drawn.
fn room(w: Wall, g: Grid, lo: vec2<f32>, hi: vec2<f32>, glow: vec3<f32>, view: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let pane = (hi - lo) * g.pitch;
    let q = clamp((g.at - lo) / (hi - lo), vec2<f32>(0.001), vec2<f32>(0.999));
    let along = cross(vec3<f32>(0.0, 0.0, 1.0), n);
    var dir = vec3<f32>(dot(view, along) / pane.x, view.z / pane.y, max(dot(view, -n), 1e-4) / (pane.x * 0.9));
    dir = select(dir, vec3<f32>(1e-5), abs(dir) < vec3<f32>(1e-5));
    let tx = select(-q.x, 1.0 - q.x, dir.x > 0.0) / dir.x;
    let ty = select(-q.y, 1.0 - q.y, dir.y > 0.0) / dir.y;
    let tz = 1.0 / dir.z;
    let t = min(min(tx, ty), tz);
    let depth = t * dir.z;
    var shade = 0.6;
    if (t == tz) {
        // The back wall, with a darker band of furniture along its foot.
        let hy = q.y + dir.y * t;
        shade = 0.95 - 0.35 * (1.0 - smoothstep(0.25, 0.32, hy));
    } else if (t == ty) {
        // A lamp-lit ceiling, a dim floor.
        shade = select(0.4, 1.25, dir.y > 0.0);
    }
    shade *= mix(1.0, 0.65, depth);
    let r = cell_rand(w.block, w.face + 31u, g.cell);
    let drawn = step(r, 0.22);
    let curtain = 0.7 + 0.15 * step(0.5, fract(q.x * 9.0 + r * 5.0));
    return glow * mix(mix(shade, curtain, drawn), 0.8, 1.0 - g.detail);
}

// A pane on wall `w`: old glass whose ripples bend the sky it mirrors and
// whose grime dulls it.
fn window_glass(view: vec3<f32>, n: vec3<f32>, w: Wall) -> vec3<f32> {
    let k = wall_skin(GLASS, w);
    let nb = bumped(n, k.bump);
    let r = reflect(view, nb);
    let f = (0.06 + 0.5 * pow(1.0 - max(dot(-view, nb), 0.0), 4.0)) * mix(0.35, 1.0, 1.0 - k.rough);
    return mix(vec3<f32>(0.015, 0.02, 0.03) + k.albedo * 0.12, sky(r) * 0.6, f);
}

// Punched windows: `lo..hi` of each bay is glass, lit in a `share` of bays.
fn punched(base: vec3<f32>, bump: vec3<f32>, w: Wall, bay: vec2<f32>, lo: vec2<f32>, hi: vec2<f32>, share: f32, warm: vec3<f32>, view: vec3<f32>, n: vec3<f32>) -> Surface {
    let g = grid(w, bay);
    let m = rect_mask(g.at, lo, hi, g.aa) * g.detail;
    let open = (hi.x - lo.x) * (hi.y - lo.y);
    let glow = lit_window(w, g, share, warm);
    let glass = window_glass(view, n, w);
    // Far off, a bay is its average: wall with a share of window.
    let far = (1.0 - g.detail) * open;
    var s = matte(base * (1.0 - m - far * 0.8));
    s.emission = (glass * 0.4) * (m + far) + room(w, g, lo, hi, glow, view, n) * m + glow * far * 0.85;
    // A sill under each window catches the light.
    let sill = rect_mask(g.at, vec2<f32>(lo.x - 0.04, lo.y - 0.06), vec2<f32>(hi.x + 0.04, lo.y), g.aa) * g.detail;
    s.albedo = mix(s.albedo, base * 1.5 + 0.05, sill * 0.7);
    s.bump = normalize(mix(bump, FLAT, clamp(m + far + sill, 0.0, 1.0)));
    return s;
}

fn office(w: Wall, floor_h: f32, view: vec3<f32>, n: vec3<f32>) -> Surface {
    let g = grid(w, vec2<f32>(floor_h * 1.3, floor_h));
    // Float glass: flatter than old panes, but no pane is perfectly flat
    // or perfectly clean.
    let pane_k = wall_skin(GLASS, w);
    let nb = bumped(n, mix(FLAT, pane_k.bump, 0.4));
    let r = reflect(view, nb);
    let fresnel = (0.12 + 0.88 * pow(1.0 - max(dot(-view, nb), 0.0), 3.0)) * mix(0.6, 1.0, 1.0 - pane_k.rough);
    let deep = vec3<f32>(0.02, 0.05, 0.08);
    // Panels are never quite coplanar: each mirrors a slightly different sky.
    let wobble = (cell_rand(w.block, w.face + 11u, g.cell) - 0.5) * 0.06 * g.detail;
    let mirror = sky(normalize(r + vec3<f32>(0.0, 0.0, wobble)));
    var glass = mix(deep, mirror * 0.85, fresnel);
    // Spandrels at each floor slab, mullions between panels.
    let spandrel = (1.0 - smoothstep(0.16 - g.aa.y, 0.16 + g.aa.y, g.at.y)) * g.detail;
    let mullion = (1.0 - rect_mask(g.at, vec2<f32>(0.03, 0.0), vec2<f32>(0.97, 1.0), g.aa)) * g.detail;
    let frame_col = vec3<f32>(0.05, 0.06, 0.07);
    let glow = lit_window(w, g, 0.2, mix(COOL_WINDOW, WARM_WINDOW, 0.35)) * 0.8;
    var s = matte(frame_col);
    let pane = (1.0 - spandrel) * (1.0 - mullion);
    s.albedo = mix(frame_col, vec3<f32>(0.10, 0.13, 0.16), spandrel);
    let lit = room(w, g, vec2<f32>(0.03, 0.16), vec2<f32>(0.97, 1.0), glow, view, n) * pane + glow * (1.0 - g.detail) * 0.7;
    s.emission = glass * (pane + (1.0 - g.detail) * 0.75) + lit * (1.0 - fresnel * 0.6);
    s.mirror = pane;
    s.gloss = 400.0;
    return s;
}

fn residential(w: Wall, floor_h: f32, tone: f32, view: vec3<f32>, n: vec3<f32>) -> Surface {
    // Bare brick, or ochre plaster flaking off it.
    let layer = select(BRICK, PLASTER, rand2(w.block, 17u) < 0.45);
    let k = wall_skin(layer, w);
    var s = punched(k.albedo * tone * 0.8, k.bump, w, vec2<f32>(floor_h * 1.4, floor_h), vec2<f32>(0.28, 0.28), vec2<f32>(0.72, 0.82), 0.38, WARM_WINDOW, view, n);
    // A concrete slab edge every other floor, like balconies.
    let g = grid(w, vec2<f32>(floor_h * 1.4, floor_h * 2.0));
    let slab = rect_mask(g.at, vec2<f32>(0.04, 0.0), vec2<f32>(0.96, 0.06), g.aa) * g.detail;
    s.albedo = mix(s.albedo, vec3<f32>(0.55, 0.52, 0.48) * tone, slab);
    s.emission *= 1.0 - slab;
    s.bump = normalize(mix(s.bump, FLAT, slab));
    return s;
}

fn mixed(w: Wall, floor_h: f32, tone: f32, view: vec3<f32>, n: vec3<f32>) -> Surface {
    let g = grid(w, vec2<f32>(floor_h * 1.1, floor_h));
    // Render is too plain to hide its tile, so a second, larger sample at
    // an unrelated scale breaks up the repeat.
    let k = wall_skin(STUCCO, w);
    let wide = wall_skin(STUCCO, Wall(w.uv * 0.37, w.size, w.aa, w.face, w.block + 7u, w.dx * 0.37, w.dy * 0.37));
    var concrete = mix(k.albedo, wide.albedo, 0.5) * tone * 1.05;
    concrete *= 0.92 + 0.16 * cell_rand(w.block, w.face + 3u, floor(g.cell / vec2<f32>(3.0, 2.0))) * g.detail;
    // Ribbon windows: a band across each floor, broken by thin mullions.
    let band = rect_mask(g.at, vec2<f32>(-1.0, 0.36), vec2<f32>(2.0, 0.78), g.aa);
    let mullion = 1.0 - rect_mask(g.at, vec2<f32>(0.04, -1.0), vec2<f32>(0.96, 2.0), g.aa);
    let m = band * (1.0 - mullion * 0.8) * g.detail;
    let far = (1.0 - g.detail) * 0.38;
    var s = matte(concrete * (1.0 - m - far * 0.8));
    let glow = lit_window(w, g, 0.28, WARM_WINDOW);
    s.emission = window_glass(view, n, w) * 0.5 * (m + far) + room(w, g, vec2<f32>(0.04, 0.36), vec2<f32>(0.96, 0.78), glow, view, n) * m + glow * far * 0.85;
    s.mirror = m * 0.5;
    s.gloss = 120.0 * m;
    s.bump = normalize(mix(k.bump, FLAT, clamp(m + far, 0.0, 1.0)));
    return s;
}

fn warehouse(w: Wall, floor_h: f32, tone: f32, view: vec3<f32>, n: vec3<f32>) -> Surface {
    // Rusting sheet steel, more of it rust the older the shed.
    let k = wall_skin(IRON, w);
    var steel = mix(vec3<f32>(0.36, 0.39, 0.41), k.albedo * 1.4, 0.75) * tone;
    // Corrugations: ridges that catch the light and shadow alternately.
    let ridge = floor_h * 0.12;
    let fine = 1.0 - smoothstep(0.1, 0.4, w.aa.x / ridge);
    let phase = w.uv.x / ridge * 6.2832;
    var s = matte(steel);
    s.gloss = 30.0 * (1.0 - k.rough);
    s.bump = normalize(k.bump + vec3<f32>(cos(phase) * 0.35 * fine, 0.0, 0.0));
    // A clerestory strip under the eaves.
    let from_top = w.size.y - w.uv.y;
    let strip = rect_mask(vec2<f32>(w.uv.x, from_top), vec2<f32>(floor_h * 0.2, floor_h * 0.25), vec2<f32>(w.size.x - floor_h * 0.2, floor_h * 0.55), w.aa);
    let g = grid(w, vec2<f32>(floor_h * 2.4, floor_h * 2.0));
    s.albedo *= 1.0 - strip;
    s.emission += (window_glass(view, n, w) * 0.5 + lit_window(w, g, 0.3, WARM_WINDOW) * 0.6) * strip;
    // Roll-up loading doors at street level.
    let door = rect_mask(g.at, vec2<f32>(0.25, 0.0), vec2<f32>(0.75, 0.5), g.aa) * step(g.cell.y, 0.5) * g.detail;
    // Doors of green boarding, its paint flaking.
    let boards = wall_skin(WOOD, w);
    s.albedo = mix(s.albedo, boards.albedo * 0.7 * tone, door);
    s.bump = normalize(mix(s.bump, boards.bump, door));
    s.emission += WARM_WINDOW * 0.5 * door * step(0.75, cell_rand(w.block, w.face, g.cell));
    return s;
}

fn gallery(w: Wall, floor_h: f32, tone: f32, view: vec3<f32>, n: vec3<f32>) -> Surface {
    let k = wall_skin(STONE, w);
    let stone = k.albedo * tone;
    var s = punched(stone, k.bump, w, vec2<f32>(floor_h * 1.2, floor_h * 2.0), vec2<f32>(0.3, 0.12), vec2<f32>(0.7, 0.86), 0.3, WARM_WINDOW, view, n);
    // Pilasters stand proud of the wall between the windows.
    let g = grid(w, vec2<f32>(floor_h * 1.2, floor_h * 2.0));
    let pilaster = (1.0 - rect_mask(g.at, vec2<f32>(0.1, -1.0), vec2<f32>(0.9, 2.0), g.aa)) * g.detail;
    s.albedo = mix(s.albedo, stone * 1.15, pilaster);
    // A cornice band under the roof line, with its shadow beneath.
    let from_top = w.size.y - w.uv.y;
    let cornice = 1.0 - smoothstep(floor_h * 0.25 - w.aa.y, floor_h * 0.25 + w.aa.y, from_top);
    let under = smoothstep(floor_h * 0.25, floor_h * 0.3, from_top) * (1.0 - smoothstep(floor_h * 0.3, floor_h * 0.45, from_top));
    s.albedo = mix(s.albedo, stone * 1.25, cornice) * (1.0 - under * 0.5);
    s.emission *= 1.0 - cornice;
    return s;
}

fn entertainment(w: Wall, floor_h: f32, tone: f32, view: vec3<f32>, n: vec3<f32>) -> Surface {
    var s = punched(vec3<f32>(0.05, 0.035, 0.07) * tone, FLAT, w, vec2<f32>(floor_h * 1.2, floor_h), vec2<f32>(0.25, 0.3), vec2<f32>(0.75, 0.78), 0.45, vec3<f32>(1.0, 0.45, 0.75), view, n);
    let neon = array<vec3<f32>, 3>(vec3<f32>(1.0, 0.12, 0.6), vec3<f32>(0.1, 0.85, 1.0), vec3<f32>(1.0, 0.75, 0.15));
    let first = pcg(w.block) % 3u;
    // Neon bands every other floor.
    let fl = floor(w.uv.y / floor_h);
    let at = fract(w.uv.y / floor_h);
    let band_aa = w.aa.y / floor_h;
    let band = rect_mask(vec2<f32>(0.5, at), vec2<f32>(0.0, 0.9), vec2<f32>(1.0, 0.97), vec2<f32>(0.0, band_aa)) * step(0.5, fract(fl * 0.5));
    let colour = neon[(first + u32(fl / 2.0)) % 3u];
    s.emission += colour * band * 5.0;
    // A tall blade sign down one side.
    let x = (pcg(w.block * 3u + w.face) % 60u);
    let u0 = w.size.x * (0.08 + f32(x) / 100.0);
    let blade = rect_mask(w.uv, vec2<f32>(u0, floor_h * 1.3), vec2<f32>(u0 + floor_h * 0.45, max(w.size.y * 0.7, floor_h * 2.0)), w.aa);
    s.emission += neon[(first + 1u) % 3u] * blade * 6.0;
    s.albedo *= 1.0 - blade;
    // A marquee over the entrance.
    let marquee = rect_mask(w.uv, vec2<f32>(0.0, floor_h * 0.75), vec2<f32>(w.size.x, floor_h * 0.95), w.aa);
    let bulbs = step(0.5, fract(w.uv.x / (floor_h * 0.18)));
    s.emission += vec3<f32>(1.0, 0.78, 0.45) * marquee * (3.0 + 4.0 * bulbs);
    return s;
}

// The ground floor of a street-level part: tall shop windows lit from
// within, a pier between each, and an awning in the folder's colour above.
fn storefront(upper: Surface, w: Wall, floor_h: f32, tint: vec3<f32>, view: vec3<f32>, n: vec3<f32>) -> Surface {
    let shop_h = floor_h * 1.25;
    if (w.uv.y > shop_h + w.aa.y) {
        return upper;
    }
    let g = grid(Wall(w.uv, vec2<f32>(w.size.x, shop_h), w.aa, w.face, w.block, w.dx, w.dy), vec2<f32>(floor_h * 1.7, shop_h));
    let glass = rect_mask(g.at, vec2<f32>(0.08, 0.06), vec2<f32>(0.92, 0.74), g.aa);
    let awning = rect_mask(g.at, vec2<f32>(0.04, 0.78), vec2<f32>(0.96, 0.9), g.aa);
    let open = step(0.3, cell_rand(w.block, w.face + 21u, g.cell));
    let warmth = mix(WARM_WINDOW, vec3<f32>(1.0, 0.9, 0.75), cell_rand(w.block, w.face + 23u, g.cell));
    // Polished granite piers between the shops.
    let k = wall_skin(GRANITE, w);
    let pier = k.albedo * 0.45;
    var s = matte(mix(pier, tint * 0.6 + 0.04, awning));
    s.bump = normalize(mix(k.bump, FLAT, clamp(glass + awning, 0.0, 1.0)));
    s.albedo *= 1.0 - glass;
    let shop = room(w, g, vec2<f32>(0.08, 0.06), vec2<f32>(0.92, 0.74), warmth * (1.1 * open + 0.04), view, n);
    s.emission = window_glass(view, n, w) * 0.5 * glass + shop * glass;
    s.mirror = glass * 0.5;
    s.gloss = mix(60.0 * (1.0 - k.rough), 200.0, glass);
    // Far off, the shop row is its average, so it doesn't sparkle.
    let far = 1.0 - g.detail;
    s.albedo = mix(s.albedo, pier * 0.6, far);
    s.emission = mix(s.emission, warmth * 0.45, far);
    // Shops stop at the shop line.
    let below = 1.0 - smoothstep(shop_h - w.aa.y, shop_h + w.aa.y, w.uv.y);
    return Surface(
        mix(upper.albedo, s.albedo, below),
        mix(upper.emission, s.emission, below),
        mix(upper.mirror, s.mirror, below),
        mix(upper.gloss, s.gloss, below),
        normalize(mix(upper.bump, s.bump, below)),
    );
}

// Roof machinery. Its proportions say what it is: a tall narrow box is a
// timber water tank, a squat one an air handler, the rest a stair or lift
// penthouse.
fn equipment(local: vec3<f32>, size: vec3<f32>, is_roof: bool, wall: Wall, floor_h: f32, tone: f32) -> Surface {
    let aa = wall.aa;
    if (size.z > max(size.x, size.y) * 1.2) {
        let wood = vec3<f32>(0.22, 0.14, 0.09) * tone;
        if (is_roof) {
            return matte(wood * 0.7);
        }
        let stave = 0.9 + 0.1 * step(0.5, fract(wall.uv.x / (floor_h * 0.12)));
        let hoop_at = fract(wall.uv.y / (size.z / 4.0));
        let hoop = 1.0 - rect_mask(vec2<f32>(0.5, hoop_at), vec2<f32>(0.0, 0.05), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, aa.y / (size.z / 4.0)));
        return matte(mix(wood * stave, vec3<f32>(0.08), hoop));
    }
    let metal = vec3<f32>(0.40, 0.41, 0.42) * tone;
    if (size.z < floor_h * 0.7) {
        var s = matte(metal);
        s.gloss = 40.0;
        if (is_roof) {
            // A fan grille in the lid.
            let c = local.xy - size.xy * 0.5;
            let r = min(size.x, size.y) * 0.32;
            let fan = 1.0 - smoothstep(r - aa.x, r + aa.x, length(c));
            s.albedo = mix(metal, vec3<f32>(0.05), fan);
        } else {
            // Louvres along the sides.
            let louvre = step(0.5, fract(wall.uv.y / (floor_h * 0.06)));
            s.albedo *= 0.8 + 0.2 * louvre;
        }
        return s;
    }
    let concrete = vec3<f32>(0.36, 0.35, 0.33) * tone;
    if (is_roof) {
        return matte(concrete * 0.8);
    }
    var s = matte(concrete);
    // One steel door per penthouse, on its first face.
    let door = rect_mask(wall.uv, vec2<f32>(wall.size.x * 0.4, 0.0), vec2<f32>(wall.size.x * 0.4 + floor_h * 0.35, floor_h * 0.7), aa) * step(f32(wall.face), 0.5);
    s.albedo = mix(s.albedo, vec3<f32>(0.12, 0.13, 0.14), door);
    return s;
}

// A steel spire with an aircraft warning light at its tip.
fn mast(local: vec3<f32>, size: vec3<f32>) -> Surface {
    var s = matte(vec3<f32>(0.12, 0.12, 0.13));
    s.gloss = 80.0;
    s.emission = vec3<f32>(6.0, 0.25, 0.15) * step(size.z * 0.96, local.z);
    return s;
}

// A flat roof: gravel or membrane, edged by a parapet.
fn roof(base: vec3<f32>, local: vec2<f32>, size: vec2<f32>, aa: vec2<f32>, floor_h: f32, block: u32) -> Surface {
    let edge = min(min(local.x, size.x - local.x), min(local.y, size.y - local.y));
    let lip = floor_h * 0.18;
    let parapet = 1.0 - smoothstep(lip - aa.x, lip + aa.x, edge);
    let n = value_noise(local / (floor_h * 0.5) + f32(block % 97u));
    var col = base * (0.85 + 0.3 * n);
    col = mix(col, base * 1.6 + 0.04, parapet);
    // Darker just inside the parapet, where it shades the roof.
    col *= 1.0 - 0.35 * smoothstep(lip * 2.5, lip, edge) * (1.0 - parapet);
    return matte(col);
}

// A street at `world`, read from the street map: asphalt with a faint wet
// sheen, a pavement along each kerb with lamps whose light pools on the
// road, a line down the middle and zebra crossings at the junctions.
fn street(world: vec3<f32>, aa: vec2<f32>, wdx: vec2<f32>, wdy: vec2<f32>, view: vec3<f32>) -> Surface {
    let floor_h = frame.sun.w;
    let w = frame.world;
    let uv = (world.xy - w.xy) / (w.zw - w.xy);
    let m = textureSampleLevel(street_map, street_sampler, uv, 0.0);
    let dims = vec2<f32>(textureDimensions(street_map));
    let flags = textureLoad(street_map, vec2<i32>(clamp(uv * dims, vec2<f32>(0.0), dims - 1.0)), 0);
    let width = m.y * frame.streets.y;
    let d = m.x * width;
    let px = max(max(aa.x, aa.y), 1e-6);
    let show = frame.streets.x;

    let grain = value_noise(world.xy / (floor_h * 0.35)) * 0.6 + value_noise(world.xy / (floor_h * 0.08)) * 0.4;
    // Lanes are cobbled, wider streets asphalt; both wet.
    let cobbled = m.y > 0.0 && m.y < 0.75;
    let road = skin(select(ASPHALT, COBBLE, cobbled), world.xy, wdx, wdy, 0u);
    var s = matte(road.albedo * select(1.1, 0.5, cobbled) * (0.8 + 0.4 * grain));
    s.bump = road.bump;
    let n = road.bump;
    let wet = 1.0 - road.rough;
    let fresnel = pow(1.0 - max(dot(-view, n), 0.0), 5.0);
    s.emission = sky(reflect(view, n)) * (0.02 + 0.35 * fresnel) * (0.4 + 0.9 * wet) * (0.6 + 0.4 * grain);
    s.gloss = 60.0;
    s.mirror = 0.1 + 0.2 * wet;
    if (width <= 0.0) {
        return s;
    }
    // How well this street's details resolve at this distance.
    let detail = (1.0 - smoothstep(0.02, 0.08, px / width)) * show;

    // Which way the street runs: across the steepest rise in kerb distance.
    let texel = 1.0 / dims;
    let gx = textureSampleLevel(street_map, street_sampler, uv + vec2<f32>(texel.x, 0.0), 0.0).x - textureSampleLevel(street_map, street_sampler, uv - vec2<f32>(texel.x, 0.0), 0.0).x;
    let gy = textureSampleLevel(street_map, street_sampler, uv + vec2<f32>(0.0, texel.y), 0.0).x - textureSampleLevel(street_map, street_sampler, uv - vec2<f32>(0.0, texel.y), 0.0).x;
    let along = select(world.x, world.y, abs(gx) > abs(gy));
    let crossing = max(flags.z, step(0.25, flags.w));

    // Pavement and kerb.
    let walk = min(0.2 * width, floor_h * 0.9);
    let on_walk = (1.0 - smoothstep(walk - px, walk + px, d)) * detail;
    let flags_k = skin(SLAB, world.xy, wdx, wdy, 0u);
    let paving = flags_k.albedo * 0.55 * (0.85 + 0.3 * grain);
    s.albedo = mix(s.albedo, paving, on_walk);
    s.bump = normalize(mix(s.bump, flags_k.bump, on_walk));
    s.emission *= 1.0 - on_walk * 0.7;
    let kerb = (1.0 - smoothstep(0.0, px * 1.5 + floor_h * 0.03, abs(d - walk))) * detail;
    s.albedo = mix(s.albedo, vec3<f32>(0.32, 0.31, 0.29), kerb);

    // The middle line: solid yellow on the widest streets, dashed white on
    // the rest.
    let line_w = max(width * 0.012, px * 0.75);
    let middle = smoothstep(width * 0.5 - line_w - px, width * 0.5 - line_w + px, d) * (1.0 - crossing) * detail;
    let widest = step(0.99, m.y);
    let dash = mix(step(0.45, fract(along / (floor_h * 1.4))), 1.0, widest);
    let paint = mix(vec3<f32>(0.55, 0.55, 0.5), vec3<f32>(0.6, 0.42, 0.08), widest);
    s.albedo = mix(s.albedo, paint, middle * dash * 0.8);

    // Zebra crossings: bars running with the traffic.
    let zebra_along_x = flags.w > 0.25 && flags.w < 0.75;
    let bar_at = select(world.x, world.y, zebra_along_x);
    let bar_pitch = floor_h * 0.22;
    let bars = step(0.5, fract(bar_at / bar_pitch)) * (1.0 - smoothstep(0.2, 0.45, px / bar_pitch));
    let zebra = step(0.25, flags.w) * (1.0 - on_walk) * bars * detail;
    s.albedo = mix(s.albedo, vec3<f32>(0.5, 0.5, 0.48), zebra * 0.85);

    // Street lamps along the kerb, every few floors, lighting a pool round
    // their foot.
    let spacing = floor_h * 4.0;
    let lamp_along = (fract(along / spacing) - 0.5) * spacing;
    let lamp_across = d - walk * 0.7;
    let r2 = (lamp_along * lamp_along + lamp_across * lamp_across) / (floor_h * floor_h);
    let lamps = (1.0 - crossing) * show * (1.0 - smoothstep(0.05, 0.2, px / width));
    let pool = exp(-r2 * 2.5) * lamps;
    let bulb_r2 = 0.002 + px * px / (floor_h * floor_h);
    let bulb = (1.0 - smoothstep(bulb_r2, bulb_r2 * 2.0, r2)) * lamps;
    s.emission += vec3<f32>(1.0, 0.72, 0.42) * (s.albedo * 2.5 * pool + 2.5 * bulb);
    return s;
}

fn ground(world: vec3<f32>, aa: vec2<f32>, wdx: vec2<f32>, wdy: vec2<f32>, view: vec3<f32>) -> Surface {
    let w = frame.world;
    let scale = frame.eye.w;
    let inside = world.x > w.x && world.x < w.z && world.y > w.y && world.y < w.w;
    let p = world.xy / (scale * 0.004);
    var col = vec3<f32>(0.045, 0.045, 0.05) * (0.85 + 0.3 * value_noise(p));
    var s = matte(col);
    if (inside) {
        s = street(world, aa, wdx, wdy, view);
    } else {
        // The suburbs beyond: dark land strewn with distant lights.
        let margin = max(max(w.x - world.x, world.x - w.z), max(w.y - world.y, world.y - w.w));
        s.albedo = mix(col, vec3<f32>(0.03, 0.03, 0.028), smoothstep(0.0, scale * 0.05, margin));
        let cell = scale * 0.012;
        let c = floor(world.xy / cell);
        let r = rand2(u32(i32(c.x) + 100000), u32(i32(c.y) + 100000));
        let f = fract(world.xy / cell) - 0.5;
        let size = max(0.06, length(aa / cell) * 0.7);
        let spot = 1.0 - smoothstep(size * 0.5, size, length(f));
        // Lights gather in towns and thin out between them.
        let town = smoothstep(0.45, 0.75, value_noise(world.xy / (scale * 0.25)));
        let light = step(1.0 - 0.35 * town, r) * spot * smoothstep(scale * 0.04, scale * 0.15, margin);
        s.emission = mix(WARM_WINDOW, vec3<f32>(0.9, 0.9, 1.0), step(0.95, r)) * light * 1.5 / (1.0 + size * 6.0);
    }
    return s;
}

@fragment
fn fs_city(in: BoxOut) -> @location(0) vec4<f32> {
    // Derivatives first, while every pixel still runs the same code.
    let dl = fwidth(in.local);
    let dw = fwidth(in.world);
    let n = normalize(in.normal);
    let view = normalize(in.world - frame.eye.xyz);
    let floor_h = frame.sun.w;
    let mat = in.material & (AT_STREET - 1u);
    let at_street = (in.material & AT_STREET) != 0u;
    let tone = (0.86 + 0.28 * rand2(in.block, 3u)) * in.weathering;

    let is_roof = n.z > 0.5;
    let is_wall = abs(n.z) < 0.5;
    var face = 0u;
    var uv = in.local.xy;
    var span = in.size.xy;
    var aa = dl.xy;
    if (is_wall) {
        if (abs(n.x) > 0.5) {
            uv = vec2<f32>(select(in.size.y - in.local.y, in.local.y, n.x > 0.0), in.local.z);
            span = in.size.yz;
            aa = dl.yz;
            face = select(1u, 0u, n.x > 0.0);
        } else {
            uv = vec2<f32>(select(in.local.x, in.size.x - in.local.x, n.y > 0.0), in.local.z);
            span = in.size.xz;
            aa = dl.xz;
            face = select(3u, 2u, n.y > 0.0);
        }
    }
    // Derivatives again, for the materials' textures, sampled in branches.
    let wdx = dpdx(in.world.xy);
    let wdy = dpdy(in.world.xy);
    let wall = Wall(uv, span, aa, face, in.block, dpdx(uv), dpdy(uv));

    var s = matte(vec3<f32>(0.3));
    if (mat == GROUND) {
        s = ground(in.world, dw.xy, wdx, wdy, view);
    } else if (mat == 0u) {
        // An opened folder's top is the streets between its children; its
        // sides are kerbstone tinted with the folder's colour.
        let paving = mix(vec3<f32>(0.26, 0.25, 0.24), in.tint * 0.55, 0.35);
        if (is_roof) {
            s = street(in.world, dw.xy, wdx, wdy, view);
        } else {
            s = matte(paving * 0.6);
        }
    } else if (mat <= 6u) {
        if (is_roof) {
            var base = vec3<f32>(0.16, 0.16, 0.15);
            switch mat {
                case 1u: { base = vec3<f32>(0.10, 0.12, 0.14); }
                case 2u: { base = vec3<f32>(0.09, 0.06, 0.10); }
                case 3u: { base = vec3<f32>(0.07, 0.15, 0.05); }
                case 4u: { base = vec3<f32>(0.30, 0.32, 0.33); }
                case 5u: { base = vec3<f32>(0.20, 0.10, 0.08); }
                default: {}
            }
            s = roof(mix(base, in.tint * 0.4, 0.25) * tone, in.local.xy, in.size.xy, aa, floor_h, in.block);
            if (mat == 4u) {
                // Skylight strips run the length of a shed's roof.
                let across = select(in.local.x, in.local.y, in.size.x > in.size.y);
                let pitch = floor_h * 2.2;
                let fine = 1.0 - smoothstep(0.1, 0.35, max(aa.x, aa.y) / pitch);
                let strip = rect_mask(vec2<f32>(fract(across / pitch), 0.5), vec2<f32>(0.35, 0.0), vec2<f32>(0.65, 1.0), vec2<f32>(max(aa.x, aa.y) / pitch, 0.0)) * fine;
                let inside = step(floor_h * 0.5, min(min(in.local.x, in.size.x - in.local.x), min(in.local.y, in.size.y - in.local.y)));
                let k = strip * inside;
                s.albedo *= 1.0 - k * 0.8;
                s.emission += (window_glass(view, n, wall) * 0.5 + WARM_WINDOW * 0.25) * k;
            } else if (mat == 3u) {
                // Planted roofs: grass and shrubs in patches.
                let p = in.local.xy / floor_h;
                let patchy = value_noise(p * 0.7 + f32(in.block % 53u)) * 0.6 + value_noise(p * 2.3) * 0.4;
                let green = mix(vec3<f32>(0.05, 0.10, 0.03), vec3<f32>(0.11, 0.17, 0.05), patchy) * tone;
                let edge = min(min(in.local.x, in.size.x - in.local.x), min(in.local.y, in.size.y - in.local.y));
                s.albedo = mix(s.albedo, green, smoothstep(floor_h * 0.3, floor_h * 0.45, edge));
            }
        } else {
            switch mat {
                case 1u: { s = office(wall, floor_h, view, n); }
                case 2u: { s = entertainment(wall, floor_h, tone, view, n); }
                case 3u: { s = gallery(wall, floor_h, tone, view, n); }
                case 4u: { s = warehouse(wall, floor_h, tone, view, n); }
                case 5u: { s = residential(wall, floor_h, tone, view, n); }
                default: { s = mixed(wall, floor_h, tone, view, n); }
            }
            if (at_street && mat != 4u) {
                s = storefront(s, wall, floor_h, in.tint, view, n);
            }
        }
    } else if (mat == EQUIPMENT) {
        s = equipment(in.local, in.size, is_roof, wall, floor_h, tone);
    } else if (mat == MAST) {
        s = mast(in.local, in.size);
    }

    // Light: the low sun, a sky dome above and warm bounce from below.
    let sun = frame.sun.xyz;
    let lit = shadow(in.world, n);
    // The material's relief tilts the normal it is lit by.
    let nb = bumped(n, s.bump);
    let diffuse = max(dot(nb, sun), 0.0) * lit * step(0.0, dot(n, sun));
    let hemi = mix(vec3<f32>(0.10, 0.06, 0.05), vec3<f32>(0.20, 0.22, 0.38), nb.z * 0.5 + 0.5);
    let ao = textureSampleLevel(ao_map, street_sampler, in.pos.xy / frame.view.xy, 0.0).r;
    var col = s.albedo * (SUN_COLOR * SUN_POWER * diffuse + hemi * ao) + s.emission;
    if (s.gloss > 0.0) {
        let h = normalize(sun - view);
        col += SUN_COLOR * 6.0 * pow(max(dot(nb, h), 0.0), s.gloss) * lit * max(s.mirror, 0.25);
    }

    // Hovered and selected buildings light up.
    let rim = pow(1.0 - abs(dot(n, view)), 2.0);
    if (frame.pick.y != 0u && in.block == frame.pick.y - 1u) {
        col = col * 1.15 + vec3<f32>(0.45, 0.36, 0.05) * (0.35 + rim);
    }
    if (frame.pick.x != 0u && in.block == frame.pick.x - 1u) {
        col = col * 1.25 + vec3<f32>(0.18, 0.2, 0.25) * (0.3 + rim);
    }
    return vec4<f32>(fog(col, in.world), 1.0);
}
