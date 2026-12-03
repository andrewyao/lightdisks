// Turns the city's HDR image into the panel's pixels: bright parts bleed into
// a soft glow, then everything is tonemapped and graded.

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var glow: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

struct FullOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> FullOut {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    var out: FullOut;
    out.pos = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2<f32>(uv.x, 1.0 - uv.y);
    return out;
}

// What shines past white, averaged over the source pixels under each target
// pixel.
@fragment
fn fs_bright(in: FullOut) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(src));
    var sum = vec3<f32>(0.0);
    for (var y = -1; y <= 1; y += 2) {
        for (var x = -1; x <= 1; x += 2) {
            let c = textureSampleLevel(src, smp, in.uv + vec2<f32>(f32(x), f32(y)) * texel, 0.0).rgb;
            let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
            sum += c * smoothstep(0.9, 2.2, luma);
        }
    }
    return vec4<f32>(sum / 4.0, 1.0);
}

fn blur(uv: vec2<f32>, dir: vec2<f32>) -> vec4<f32> {
    let texel = dir / vec2<f32>(textureDimensions(src));
    let w = array<f32, 5>(0.227, 0.195, 0.122, 0.054, 0.016);
    var sum = textureSampleLevel(src, smp, uv, 0.0).rgb * w[0];
    for (var i = 1; i < 5; i++) {
        let o = texel * f32(i) * 1.5;
        sum += textureSampleLevel(src, smp, uv + o, 0.0).rgb * w[i];
        sum += textureSampleLevel(src, smp, uv - o, 0.0).rgb * w[i];
    }
    return vec4<f32>(sum, 1.0);
}

@fragment
fn fs_blur_h(in: FullOut) -> @location(0) vec4<f32> {
    return blur(in.uv, vec2<f32>(1.0, 0.0));
}

@fragment
fn fs_blur_v(in: FullOut) -> @location(0) vec4<f32> {
    return blur(in.uv, vec2<f32>(0.0, 1.0));
}

// Narkowicz's fit of the ACES filmic curve.
fn aces(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn graded(uv: vec2<f32>) -> vec3<f32> {
    let hdr = textureSampleLevel(src, smp, uv, 0.0).rgb;
    let bloom = textureSampleLevel(glow, smp, uv, 0.0).rgb;
    var c = aces((hdr + bloom * 0.7) * 1.1);
    // Lift the shadows toward violet, as dusk does.
    c += vec3<f32>(0.012, 0.006, 0.022) * (1.0 - c);
    let d = uv - 0.5;
    c *= 1.0 - 0.35 * dot(d, d);
    return c;
}

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

// egui's own pass wants gamma-encoded colour unless its target is sRGB.
@fragment
fn fs_composite_gamma(in: FullOut) -> @location(0) vec4<f32> {
    return vec4<f32>(to_srgb(graded(in.uv)), 1.0);
}

@fragment
fn fs_composite_linear(in: FullOut) -> @location(0) vec4<f32> {
    return vec4<f32>(graded(in.uv), 1.0);
}
