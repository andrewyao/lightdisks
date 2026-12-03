// The city at dusk: sky, ground and buildings, lit by a low sun, written to a
// linear HDR target that post.wgsl tonemaps.

struct Frame {
    view_proj: mat4x4<f32>,
    sun_view_proj: mat4x4<f32>,
    // xyz: the eye. w: the city's width, which every length is a share of.
    eye: vec4<f32>,
    // xyz: toward the sun. w: floor height.
    sun: vec4<f32>,
    // View axes scaled to NDC; see `Projection::axes`.
    cam_right: vec4<f32>,
    cam_up: vec4<f32>,
    cam_fwd: vec4<f32>,
    // The city's footprint: x0, y0, x1, y1.
    world: vec4<f32>,
    // x: hovered block + 1, y: selected block + 1; 0 for none.
    pick: vec4<u32>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var shadow_map: texture_depth_2d;
@group(1) @binding(1) var shadow_sampler: sampler_comparison;

const GROUND: u32 = 7u;
const NO_BLOCK: u32 = 0xffffffffu;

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
};

fn matte(albedo: vec3<f32>) -> Surface {
    return Surface(albedo, vec3<f32>(0.0), 0.0, 0.0);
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
};

fn grid(w: Wall, bay: vec2<f32>) -> Grid {
    let count = max(floor(w.size / bay), vec2<f32>(1.0));
    let pitch = w.size / count;
    let p = w.uv / pitch;
    let aa = w.aa / pitch;
    let detail = 1.0 - smoothstep(0.12, 0.35, max(aa.x, aa.y));
    return Grid(fract(p), min(floor(p), count - 1.0), aa, detail);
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

fn window_glass(view: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let r = reflect(view, n);
    let f = 0.06 + 0.5 * pow(1.0 - max(dot(-view, n), 0.0), 4.0);
    return mix(vec3<f32>(0.015, 0.02, 0.03), sky(r) * 0.6, f);
}

// Punched windows: `lo..hi` of each bay is glass, lit in a `share` of bays.
fn punched(base: vec3<f32>, w: Wall, bay: vec2<f32>, lo: vec2<f32>, hi: vec2<f32>, share: f32, warm: vec3<f32>, view: vec3<f32>, n: vec3<f32>) -> Surface {
    let g = grid(w, bay);
    let m = rect_mask(g.at, lo, hi, g.aa) * g.detail;
    let open = (hi.x - lo.x) * (hi.y - lo.y);
    let glow = lit_window(w, g, share, warm);
    let glass = window_glass(view, n);
    // Far off, a bay is its average: wall with a share of window.
    let far = (1.0 - g.detail) * open;
    var s = matte(base * (1.0 - m - far * 0.8));
    s.emission = (glass * 0.4) * (m + far) + glow * (m + far * 0.85);
    // A sill under each window catches the light.
    let sill = rect_mask(g.at, vec2<f32>(lo.x - 0.04, lo.y - 0.06), vec2<f32>(hi.x + 0.04, lo.y), g.aa) * g.detail;
    s.albedo = mix(s.albedo, base * 1.5 + 0.05, sill * 0.7);
    return s;
}

fn office(w: Wall, floor_h: f32, view: vec3<f32>, n: vec3<f32>) -> Surface {
    let g = grid(w, vec2<f32>(floor_h * 1.3, floor_h));
    let r = reflect(view, n);
    let fresnel = 0.12 + 0.88 * pow(1.0 - max(dot(-view, n), 0.0), 3.0);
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
    var s = Surface(frame_col, vec3<f32>(0.0), 0.0, 0.0);
    let pane = (1.0 - spandrel) * (1.0 - mullion);
    s.albedo = mix(frame_col, vec3<f32>(0.10, 0.13, 0.16), spandrel);
    s.emission = glass * (pane + (1.0 - g.detail) * 0.75) + glow * (pane + (1.0 - g.detail) * 0.7) * (1.0 - fresnel * 0.6);
    s.mirror = pane;
    s.gloss = 400.0;
    return s;
}

fn residential(w: Wall, floor_h: f32, tone: f32, view: vec3<f32>, n: vec3<f32>) -> Surface {
    var brick = vec3<f32>(0.30, 0.10, 0.06) * tone;
    // Courses of brick, a shade apart, with pale mortar between.
    let course = floor_h / 9.0;
    let row = floor(w.uv.y / course);
    let bx = (w.uv.x / (course * 2.6)) + row * 0.5;
    let fine = 1.0 - smoothstep(0.08, 0.3, w.aa.y / course);
    brick *= 0.85 + 0.3 * rand2(u32(row) + w.block * 31u, u32(floor(bx))) * fine;
    let mortar = (1.0 - rect_mask(vec2<f32>(fract(bx), fract(w.uv.y / course)), vec2<f32>(0.04, 0.12), vec2<f32>(0.96, 1.0), w.aa / course)) * fine;
    brick = mix(brick, vec3<f32>(0.42, 0.38, 0.33) * tone, mortar * 0.6);
    var s = punched(brick, w, vec2<f32>(floor_h * 1.4, floor_h), vec2<f32>(0.28, 0.28), vec2<f32>(0.72, 0.82), 0.38, WARM_WINDOW, view, n);
    // A concrete slab edge every other floor, like balconies.
    let g = grid(w, vec2<f32>(floor_h * 1.4, floor_h * 2.0));
    let slab = rect_mask(g.at, vec2<f32>(0.04, 0.0), vec2<f32>(0.96, 0.06), g.aa) * g.detail;
    s.albedo = mix(s.albedo, vec3<f32>(0.55, 0.52, 0.48) * tone, slab);
    s.emission *= 1.0 - slab;
    return s;
}

fn mixed(w: Wall, floor_h: f32, tone: f32, view: vec3<f32>, n: vec3<f32>) -> Surface {
    let g = grid(w, vec2<f32>(floor_h * 1.1, floor_h));
    var concrete = vec3<f32>(0.42, 0.40, 0.37) * tone;
    concrete *= 0.92 + 0.16 * cell_rand(w.block, w.face + 3u, floor(g.cell / vec2<f32>(3.0, 2.0))) * g.detail;
    // Ribbon windows: a band across each floor, broken by thin mullions.
    let band = rect_mask(g.at, vec2<f32>(-1.0, 0.36), vec2<f32>(2.0, 0.78), g.aa);
    let mullion = 1.0 - rect_mask(g.at, vec2<f32>(0.04, -1.0), vec2<f32>(0.96, 2.0), g.aa);
    let m = band * (1.0 - mullion * 0.8) * g.detail;
    let far = (1.0 - g.detail) * 0.38;
    var s = matte(concrete * (1.0 - m - far * 0.8));
    s.emission = window_glass(view, n) * 0.5 * (m + far) + lit_window(w, g, 0.28, WARM_WINDOW) * (m + far * 0.85);
    s.mirror = m * 0.5;
    s.gloss = 120.0 * m;
    return s;
}

fn warehouse(w: Wall, floor_h: f32, tone: f32, view: vec3<f32>, n: vec3<f32>) -> Surface {
    var steel = vec3<f32>(0.36, 0.39, 0.41) * tone;
    // Corrugations: ridges that catch the light and shadow alternately.
    let ridge = floor_h * 0.12;
    let fine = 1.0 - smoothstep(0.1, 0.4, w.aa.x / ridge);
    steel *= 1.0 + 0.18 * sin(w.uv.x / ridge * 6.2832) * fine;
    var s = matte(steel);
    s.gloss = 30.0;
    // A clerestory strip under the eaves.
    let from_top = w.size.y - w.uv.y;
    let strip = rect_mask(vec2<f32>(w.uv.x, from_top), vec2<f32>(floor_h * 0.2, floor_h * 0.25), vec2<f32>(w.size.x - floor_h * 0.2, floor_h * 0.55), w.aa);
    let g = grid(w, vec2<f32>(floor_h * 2.4, floor_h * 2.0));
    s.albedo *= 1.0 - strip;
    s.emission += (window_glass(view, n) * 0.5 + lit_window(w, g, 0.3, WARM_WINDOW) * 0.6) * strip;
    // Roll-up loading doors at street level.
    let door = rect_mask(g.at, vec2<f32>(0.25, 0.0), vec2<f32>(0.75, 0.5), g.aa) * step(g.cell.y, 0.5) * g.detail;
    let slats = 0.85 + 0.15 * step(0.5, fract(w.uv.y / (floor_h * 0.08)));
    s.albedo = mix(s.albedo, vec3<f32>(0.16, 0.17, 0.18) * slats, door);
    s.emission += WARM_WINDOW * 0.5 * door * step(0.75, cell_rand(w.block, w.face, g.cell));
    return s;
}

fn gallery(w: Wall, floor_h: f32, tone: f32, view: vec3<f32>, n: vec3<f32>) -> Surface {
    let stone = vec3<f32>(0.62, 0.55, 0.44) * tone;
    var s = punched(stone, w, vec2<f32>(floor_h * 1.2, floor_h * 2.0), vec2<f32>(0.3, 0.12), vec2<f32>(0.7, 0.86), 0.3, WARM_WINDOW, view, n);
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
    var s = punched(vec3<f32>(0.05, 0.035, 0.07) * tone, w, vec2<f32>(floor_h * 1.2, floor_h), vec2<f32>(0.25, 0.3), vec2<f32>(0.75, 0.78), 0.45, vec3<f32>(1.0, 0.45, 0.75), view, n);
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

fn ground(world: vec3<f32>, aa: vec2<f32>) -> Surface {
    let w = frame.world;
    let scale = frame.eye.w;
    let inside = world.x > w.x && world.x < w.z && world.y > w.y && world.y < w.w;
    let p = world.xy / (scale * 0.004);
    var col = vec3<f32>(0.045, 0.045, 0.05) * (0.85 + 0.3 * value_noise(p));
    var s = matte(col);
    if (!inside) {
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
    let mat = in.material;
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
    let wall = Wall(uv, span, aa, face, in.block);

    var s = matte(vec3<f32>(0.3));
    if (mat == GROUND) {
        s = ground(in.world, dw.xy);
    } else if (mat == 0u) {
        // Plaza: pavers tinted with the folder's colour, kerbed at the edge.
        let paving = mix(vec3<f32>(0.26, 0.25, 0.24), in.tint * 0.55, 0.35);
        if (is_roof) {
            let tile = floor_h * 0.6;
            let fine = 1.0 - smoothstep(0.1, 0.35, max(aa.x, aa.y) / tile);
            let joint = (1.0 - rect_mask(fract(in.local.xy / tile), vec2<f32>(0.04), vec2<f32>(0.96), aa / tile)) * fine;
            s = roof(paving * (1.0 - joint * 0.25), in.local.xy, in.size.xy, aa, floor_h * 0.7, in.block);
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
        } else {
            switch mat {
                case 1u: { s = office(wall, floor_h, view, n); }
                case 2u: { s = entertainment(wall, floor_h, tone, view, n); }
                case 3u: { s = gallery(wall, floor_h, tone, view, n); }
                case 4u: { s = warehouse(wall, floor_h, tone, view, n); }
                case 5u: { s = residential(wall, floor_h, tone, view, n); }
                default: { s = mixed(wall, floor_h, tone, view, n); }
            }
        }
    }

    // Light: the low sun, a sky dome above and warm bounce from below.
    let sun = frame.sun.xyz;
    let lit = shadow(in.world, n);
    let diffuse = max(dot(n, sun), 0.0) * lit;
    let hemi = mix(vec3<f32>(0.10, 0.06, 0.05), vec3<f32>(0.20, 0.22, 0.38), n.z * 0.5 + 0.5);
    // Walls darken toward their foot, where little sky reaches.
    var ao = 1.0;
    if (is_wall && mat != GROUND) {
        ao = 0.45 + 0.55 * smoothstep(0.0, floor_h * 3.0, in.local.z);
        ao *= 0.6 + 0.4 * smoothstep(0.0, frame.eye.w * 0.05, in.world.z);
    }
    var col = s.albedo * (SUN_COLOR * SUN_POWER * diffuse + hemi * ao) + s.emission;
    if (s.gloss > 0.0) {
        let h = normalize(sun - view);
        col += SUN_COLOR * 6.0 * pow(max(dot(n, h), 0.0), s.gloss) * lit * max(s.mirror, 0.25);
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
