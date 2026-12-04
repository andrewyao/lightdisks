// How much open sky each visible point sees, from a half-size depth buffer
// of the city: corners, street canyons and the feet of walls see less. The
// city pass darkens only its ambient light by this.

@group(1) @binding(0) var depth_map: texture_depth_2d;
@group(1) @binding(1) var raw_ao: texture_2d<f32>;

const SAMPLES: u32 = 12u;

struct FullOut {
    @builtin(position) pos: vec4<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> FullOut {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    var out: FullOut;
    out.pos = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

fn hash(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

fn unit(v: u32) -> f32 {
    return f32(hash(v)) / 4294967295.0;
}

// Distance along the view axis to what pixel `px` sees; depth is reversed
// with an infinite far plane, so it is the near distance over the depth.
fn view_depth(px: vec2<i32>) -> f32 {
    let dims = vec2<i32>(textureDimensions(depth_map));
    let d = textureLoad(depth_map, clamp(px, vec2<i32>(0), dims - 1), 0);
    return frame.view.z / max(d, 1e-9);
}

fn position(px: vec2<i32>) -> vec3<f32> {
    let dims = vec2<f32>(textureDimensions(depth_map));
    let uv = (vec2<f32>(px) + 0.5) / dims;
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let ray = frame.cam_fwd.xyz + frame.cam_right.xyz * ndc.x + frame.cam_up.xyz * ndc.y;
    return frame.eye.xyz + ray * view_depth(px);
}

// The shorter of the two one-sided differences, so a step across a
// silhouette doesn't bend the normal.
fn nearer(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    let da = a - p;
    let db = p - b;
    return select(db, da, dot(da, da) < dot(db, db));
}

@fragment
fn fs_ao(in: FullOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.pos.xy);
    if (textureLoad(depth_map, px, 0) <= 0.0) {
        return vec4<f32>(1.0);
    }
    let p = position(px);
    let dx = nearer(p, position(px + vec2<i32>(1, 0)), position(px - vec2<i32>(1, 0)));
    let dy = nearer(p, position(px + vec2<i32>(0, 1)), position(px - vec2<i32>(0, 1)));
    var n = normalize(cross(dx, dy));
    if (dot(n, frame.eye.xyz - p) < 0.0) {
        n = -n;
    }
    let depth = dot(p - frame.eye.xyz, frame.cam_fwd.xyz);
    let radius = frame.sun.w * 3.0;
    let dims = vec2<f32>(textureDimensions(depth_map));
    // A 4 by 4 tile of rotations, which the blur then averages away.
    let tile = u32(px.x & 3) + 4u * u32(px.y & 3);
    var hidden = 0.0;
    for (var i = 0u; i < SAMPLES; i++) {
        let seed = tile * 97u + i * 13u;
        var dir = normalize(vec3<f32>(unit(seed), unit(seed + 1u), unit(seed + 2u)) * 2.0 - 1.0 + vec3<f32>(1e-4));
        if (dot(dir, n) < 0.0) {
            dir = -dir;
        }
        let t = (f32(i) + 1.0) / f32(SAMPLES);
        let s = p + (dir + n * 0.15) * radius * mix(0.1, 1.0, t * t);
        let clip = frame.view_proj * vec4<f32>(s, 1.0);
        if (clip.w <= 0.0) {
            continue;
        }
        let ndc = clip.xy / clip.w;
        let at = vec2<i32>(vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * dims);
        let scene = view_depth(at);
        // Something stands in front of the sample, near enough to shade.
        let near = smoothstep(0.0, 1.0, radius / max(abs(depth - scene), 1e-6));
        hidden += step(scene, clip.w - radius * 0.04) * near;
    }
    let open = 1.0 - hidden / f32(SAMPLES);
    return vec4<f32>(open * open);
}

// Averages the 4 by 4 rotation tile, leaving out pixels at another depth so
// shade doesn't leak across silhouettes.
@fragment
fn fs_blur(in: FullOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.pos.xy);
    let dims = vec2<i32>(textureDimensions(raw_ao));
    if (textureLoad(depth_map, px, 0) <= 0.0) {
        return vec4<f32>(1.0);
    }
    let centre = view_depth(px);
    var sum = 0.0;
    var weight = 0.0;
    for (var y = -2; y < 2; y++) {
        for (var x = -2; x < 2; x++) {
            let q = clamp(px + vec2<i32>(x, y), vec2<i32>(0), dims - 1);
            let w = exp(-abs(view_depth(q) - centre) / (centre * 0.02 + 1e-6));
            sum += textureLoad(raw_ao, q, 0).r * w;
            weight += w;
        }
    }
    return vec4<f32>(sum / max(weight, 1e-6));
}
