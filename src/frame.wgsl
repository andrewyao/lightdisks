// The per-frame values every city shader reads; mirrors `Uniform` in
// render3d.rs. Prepended to city.wgsl and ssao.wgsl.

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
    // x: how strongly kerbs and markings show. y: the widest street's width.
    streets: vec4<f32>,
    // x, y: the full-size target in pixels. z: the near plane's distance.
    view: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
