//! Draws the city on the GPU: a shadow map from the low sun, the sky and
//! buildings into a multisampled HDR target, a glow from what shines brightest,
//! and a tonemapped copy into egui's own pass.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use eframe::egui;
use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, ScreenDescriptor, wgpu};

use crate::city::{self, Block, Part, Projection, StreetMap, Vec3};
use crate::color::Rgb;
use crate::layout::Rect;
use crate::materials::{self, Material};

const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SHADOW_SIZE: u32 = 2048;
/// The glow is blurred at this fraction of the panel's size.
const BLOOM_DIVISOR: u32 = 4;
/// Ambient occlusion is worked out at this fraction of the panel's size.
const AO_DIVISOR: u32 = 2;
const AO: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
/// The shader's material number for the ground.
const GROUND: u32 = 7;
/// Flags a part standing on its block's floor, mirroring `AT_STREET` in
/// city.wgsl.
const AT_STREET: u32 = 16;

/// One box, as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Instance {
    min: [f32; 3],
    material: u32,
    size: [f32; 3],
    block: u32,
    tint: [f32; 3],
    weathering: f32,
}

/// Everything in the city that the GPU draws, built once per layout.
pub struct Scene {
    instances: Vec<Instance>,
    /// Corners of the box holding the city, for aiming the sun's shadows.
    lo: Vec3,
    hi: Vec3,
    pub streets: Arc<StreetMap>,
    /// Whether the blocks stand where `streets` was drawn from, so its kerbs
    /// and markings line up with them. False while the city moves.
    settled: bool,
}

impl Scene {
    pub fn new(
        blocks: &[Block],
        parts: &[Part],
        world: Rect,
        streets: Arc<StreetMap>,
        settled: bool,
    ) -> Scene {
        let scale = world.w.max(world.h);
        let mut instances: Vec<Instance> = parts
            .iter()
            .map(|p| {
                let b = &blocks[p.block];
                let at_street = if p.min[2] == b.z { AT_STREET } else { 0 };
                Instance {
                    min: p.min,
                    material: p.material.id() | at_street,
                    size: p.size,
                    block: p.block as u32,
                    tint: linear(b.fill),
                    weathering: weathering(b.age_days),
                }
            })
            .collect();
        // Ground runs far past the city, so it meets the sky at a horizon.
        let reach = scale * 40.0;
        let (cx, cy) = (world.x + world.w / 2.0, world.y + world.h / 2.0);
        instances.push(Instance {
            min: [cx - reach, cy - reach, -scale * 0.01],
            material: GROUND,
            size: [2.0 * reach, 2.0 * reach, scale * 0.01],
            block: u32::MAX,
            tint: [0.0; 3],
            weathering: 1.0,
        });
        let margin = scale * 0.03;
        let top = parts.iter().map(Part::top).fold(scale * 0.01, f32::max);
        Scene {
            instances,
            lo: [world.x - margin, world.y - margin, -scale * 0.01],
            hi: [world.x + world.w + margin, world.y + world.h + margin, top],
            streets,
            settled,
        }
    }
}

/// How bright an untouched building's walls stay: 1 when fresh, down to 0.72
/// after six years.
fn weathering(age_days: f32) -> f32 {
    1.0 - 0.28 * (age_days / (6.0 * 365.0)).clamp(0.0, 1.0)
}

fn linear(c: Rgb) -> [f32; 3] {
    c.map(|v| (v as f32 / 255.0).powf(2.2))
}

/// The per-frame values every shader stage reads; mirrors `Frame` in
/// city.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Uniform {
    view_proj: [[f32; 4]; 4],
    sun_view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
    sun: [f32; 4],
    cam_right: [f32; 4],
    cam_up: [f32; 4],
    cam_fwd: [f32; 4],
    world: [f32; 4],
    pick: [u32; 4],
    /// x: how strongly kerbs and markings show, 0 to 1. y: the widest
    /// street's width.
    streets: [f32; 4],
    /// x, y: the full-size target in pixels. z: the near plane's distance.
    view: [f32; 4],
}

/// One frame of the city, handed to egui as a paint callback.
pub struct CityFrame {
    scene: Arc<Scene>,
    uniform: Uniform,
    size: [u32; 2],
}

/// The frame for `scene` seen through `projection`, drawn `size` pixels
/// across. `hovered` and `selected` are block indices to light up.
pub fn frame(
    scene: &Arc<Scene>,
    projection: &Projection,
    world: Rect,
    hovered: Option<usize>,
    selected: Option<usize>,
    size: [u32; 2],
) -> CityFrame {
    let scale = world.w.max(world.h);
    let sun = city::sun();
    let [right, up, fwd] = projection.axes();
    let v4 = |v: Vec3, w: f32| [v[0], v[1], v[2], w];
    let tag = |i: Option<usize>| i.map_or(0, |i| i as u32 + 1);
    CityFrame {
        scene: scene.clone(),
        uniform: Uniform {
            view_proj: projection.view_proj(),
            sun_view_proj: sun_view_proj(sun, scene.lo, scene.hi),
            eye: v4(projection.eye, scale),
            sun: v4(sun, scale * city::FLOOR),
            cam_right: v4(right, 0.0),
            cam_up: v4(up, 0.0),
            cam_fwd: v4(fwd, 0.0),
            world: [world.x, world.y, world.x + world.w, world.y + world.h],
            pick: [tag(hovered), tag(selected), 0, 0],
            streets: [
                if scene.settled { 1.0 } else { 0.0 },
                city::street_width(1, scale),
                0.0,
                0.0,
            ],
            view: [size[0] as f32, size[1] as f32, projection.near(), 0.0],
        },
        size: [size[0].max(1), size[1].max(1)],
    }
}

/// An orthographic view down the sun's rays that just holds the box `lo..hi`,
/// with depth 0 nearest the sun.
fn sun_view_proj(sun: Vec3, lo: Vec3, hi: Vec3) -> [[f32; 4]; 4] {
    let f = city::scale_v(sun, -1.0);
    let r = city::normalize(city::cross(f, [0.0, 0.0, 1.0]));
    let u = city::cross(r, f);
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for k in 0..8 {
        let p = [
            if k & 1 == 0 { lo[0] } else { hi[0] },
            if k & 2 == 0 { lo[1] } else { hi[1] },
            if k & 4 == 0 { lo[2] } else { hi[2] },
        ];
        for (a, axis) in [r, u, f].into_iter().enumerate() {
            let d = city::dot(p, axis);
            min[a] = min[a].min(d);
            max[a] = max[a].max(d);
        }
    }
    let half = |a: usize| (max[a] - min[a]) / 2.0;
    let mid = |a: usize| (max[a] + min[a]) / 2.0;
    let depth = max[2] - min[2];
    let rows = [
        row(city::scale_v(r, 1.0 / half(0)), -mid(0) / half(0)),
        row(city::scale_v(u, 1.0 / half(1)), -mid(1) / half(1)),
        row(city::scale_v(f, 1.0 / depth), -min[2] / depth),
        [0.0, 0.0, 0.0, 1.0],
    ];
    std::array::from_fn(|c| std::array::from_fn(|r| rows[r][c]))
}

fn row(v: Vec3, w: f32) -> [f32; 4] {
    [v[0], v[1], v[2], w]
}

/// GPU state that lives as long as the app, kept in egui's callback
/// resources.
pub struct CityRenderer {
    samples: u32,
    uniform: wgpu::Buffer,
    frame_group: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
    shadow_sampler: wgpu::Sampler,
    /// The materials' colour and detail maps, one layer each, and how
    /// they are sampled.
    skins: [wgpu::TextureView; 2],
    skin_sampler: wgpu::Sampler,
    surroundings_layout: wgpu::BindGroupLayout,
    ao_layout: wgpu::BindGroupLayout,
    ao_blur_layout: wgpu::BindGroupLayout,
    /// The street map last uploaded, and its texture.
    streets: Option<(Arc<StreetMap>, wgpu::TextureView)>,
    /// Shadows, streets and ambient occlusion for the city pass; remade
    /// when the street map or the targets change.
    surroundings: Option<wgpu::BindGroup>,
    depth_only: wgpu::RenderPipeline,
    ao: wgpu::RenderPipeline,
    ao_blur: wgpu::RenderPipeline,
    post_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    shadow: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
    city: wgpu::RenderPipeline,
    bright: wgpu::RenderPipeline,
    blur_h: wgpu::RenderPipeline,
    blur_v: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    uploaded: Option<(Arc<Scene>, wgpu::Buffer)>,
    targets: Option<Targets>,
}

/// Textures sized to the panel, remade when it resizes.
struct Targets {
    size: [u32; 2],
    msaa: Option<wgpu::TextureView>,
    hdr: wgpu::TextureView,
    depth: wgpu::TextureView,
    bloom_a: wgpu::TextureView,
    bloom_b: wgpu::TextureView,
    /// Half-size depth, the raw occlusion and its blur.
    ao_depth: wgpu::TextureView,
    ao_raw: wgpu::TextureView,
    ao: wgpu::TextureView,
    ao_group: wgpu::BindGroup,
    ao_blur_group: wgpu::BindGroup,
    bright_group: wgpu::BindGroup,
    blur_h_group: wgpu::BindGroup,
    blur_v_group: wgpu::BindGroup,
    composite_group: wgpu::BindGroup,
}

/// Sets up the city renderer for egui's wgpu backend.
pub fn install(state: &egui_wgpu::RenderState) {
    let renderer = CityRenderer::new(state);
    state.renderer.write().callback_resources.insert(renderer);
}

impl CityRenderer {
    fn new(state: &egui_wgpu::RenderState) -> CityRenderer {
        let device = &state.device;
        let multisampled = [HDR, DEPTH].iter().all(|&f| {
            state
                .adapter
                .get_texture_format_features(f)
                .flags
                .sample_count_supported(4)
        });
        let samples = if multisampled { 4 } else { 1 };

        let city_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("city"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(include_str!("frame.wgsl"), include_str!("city.wgsl")).into(),
            ),
        });
        let ao_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("city ao"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(include_str!("frame.wgsl"), include_str!("ssao.wgsl")).into(),
            ),
        });
        let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("city post"),
            source: wgpu::ShaderSource::Wgsl(include_str!("post.wgsl").into()),
        });

        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("city frame"),
            size: std::mem::size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("city frame"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let frame_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("city frame"),
            layout: &frame_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });

        let shadow_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("city shadow"),
            size: wgpu::Extent3d {
                width: SHADOW_SIZE,
                height: SHADOW_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("city shadow"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let skin_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        };
        let skins = skins(device, &state.queue);
        let skin_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("city skins"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let surroundings_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("city surroundings"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    texture_entry(4),
                    skin_entry(5),
                    skin_entry(6),
                    wgpu::BindGroupLayoutEntry {
                        binding: 7,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
        let depth_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Depth,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let ao_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("city ao"),
            entries: &[depth_entry(0)],
        });
        let ao_blur_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("city ao blur"),
            entries: &[depth_entry(0), texture_entry(1)],
        });

        let post_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("city post"),
            entries: &[
                texture_entry(0),
                texture_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("city post"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let layout = |groups: &[&wgpu::BindGroupLayout]| {
            let groups: Vec<Option<&wgpu::BindGroupLayout>> =
                groups.iter().map(|&g| Some(g)).collect();
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &groups,
                immediate_size: 0,
            })
        };
        let scene_layout = layout(&[&frame_layout, &surroundings_layout]);
        let shadow_only = layout(&[&frame_layout]);
        let post = layout(&[&post_layout]);
        let ao_pipeline_layout = layout(&[&frame_layout, &ao_layout]);
        let ao_blur_pipeline_layout = layout(&[&frame_layout, &ao_blur_layout]);

        let instance_attrs = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Uint32, 2 => Float32x3, 3 => Uint32, 4 => Float32x3, 5 => Float32
        ];
        let instances = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Instance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &instance_attrs,
        };
        let primitive = wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        };
        let multisample = |count| wgpu::MultisampleState {
            count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        };
        let depth = |write: bool, compare, bias| {
            Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(write),
                depth_compare: Some(compare),
                stencil: wgpu::StencilState::default(),
                bias,
            })
        };
        let target = |format| {
            [Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })]
        };
        let hdr_target = target(HDR);

        let shadow = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("city shadow"),
            layout: Some(&shadow_only),
            vertex: wgpu::VertexState {
                module: &city_shader,
                entry_point: Some("vs_shadow"),
                buffers: &[Some(instances.clone())],
                compilation_options: Default::default(),
            },
            primitive,
            depth_stencil: depth(
                true,
                wgpu::CompareFunction::LessEqual,
                wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 2.0,
                    clamp: 0.0,
                },
            ),
            multisample: multisample(1),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });
        let sky = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("city sky"),
            layout: Some(&scene_layout),
            vertex: wgpu::VertexState {
                module: &city_shader,
                entry_point: Some("vs_full"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive,
            depth_stencil: depth(
                false,
                wgpu::CompareFunction::Always,
                wgpu::DepthBiasState::default(),
            ),
            multisample: multisample(samples),
            fragment: Some(wgpu::FragmentState {
                module: &city_shader,
                entry_point: Some("fs_sky"),
                targets: &hdr_target,
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        // Depth is reversed: nearer is greater.
        let city = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("city"),
            layout: Some(&scene_layout),
            vertex: wgpu::VertexState {
                module: &city_shader,
                entry_point: Some("vs_city"),
                buffers: &[Some(instances.clone())],
                compilation_options: Default::default(),
            },
            primitive,
            depth_stencil: depth(
                true,
                wgpu::CompareFunction::Greater,
                wgpu::DepthBiasState::default(),
            ),
            multisample: multisample(samples),
            fragment: Some(wgpu::FragmentState {
                module: &city_shader,
                entry_point: Some("fs_city"),
                targets: &hdr_target,
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        // Depth is reversed here too.
        let depth_only = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("city depth"),
            layout: Some(&shadow_only),
            vertex: wgpu::VertexState {
                module: &city_shader,
                entry_point: Some("vs_city"),
                buffers: &[Some(instances.clone())],
                compilation_options: Default::default(),
            },
            primitive,
            depth_stencil: depth(
                true,
                wgpu::CompareFunction::Greater,
                wgpu::DepthBiasState::default(),
            ),
            multisample: multisample(1),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });
        let ao_target = target(AO);
        let ao_pass = |label, entry, layout| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &ao_shader,
                    entry_point: Some("vs_full"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                primitive,
                depth_stencil: None,
                multisample: multisample(1),
                fragment: Some(wgpu::FragmentState {
                    module: &ao_shader,
                    entry_point: Some(entry),
                    targets: &ao_target,
                    compilation_options: Default::default(),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let ao = ao_pass("city ao", "fs_ao", &ao_pipeline_layout);
        let ao_blur = ao_pass("city ao blur", "fs_blur", &ao_blur_pipeline_layout);
        let full = |label, entry, targets: &[Option<wgpu::ColorTargetState>]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&post),
                vertex: wgpu::VertexState {
                    module: &post_shader,
                    entry_point: Some("vs_full"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                primitive,
                depth_stencil: None,
                multisample: multisample(1),
                fragment: Some(wgpu::FragmentState {
                    module: &post_shader,
                    entry_point: Some(entry),
                    targets,
                    compilation_options: Default::default(),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let bright = full("city bright", "fs_bright", &hdr_target);
        let blur_h = full("city blur h", "fs_blur_h", &hdr_target);
        let blur_v = full("city blur v", "fs_blur_v", &hdr_target);
        let composite = full(
            "city composite",
            if state.target_format.is_srgb() {
                "fs_composite_linear"
            } else {
                "fs_composite_gamma"
            },
            &target(state.target_format),
        );

        CityRenderer {
            samples,
            uniform,
            frame_group,
            shadow_view,
            shadow_sampler,
            skins,
            skin_sampler,
            surroundings_layout,
            ao_layout,
            ao_blur_layout,
            streets: None,
            surroundings: None,
            depth_only,
            ao,
            ao_blur,
            post_layout,
            sampler,
            shadow,
            sky,
            city,
            bright,
            blur_h,
            blur_v,
            composite,
            uploaded: None,
            targets: None,
        }
    }

    /// Writes `scene` into the instance buffer, reusing it while it is big
    /// enough, since an animated city brings a new scene every frame.
    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Arc<Scene>) {
        if self
            .uploaded
            .as_ref()
            .is_some_and(|(s, _)| Arc::ptr_eq(s, scene))
        {
            return;
        }
        let bytes: &[u8] = bytemuck::cast_slice(&scene.instances);
        let buffer = match self.uploaded.take() {
            Some((_, buffer)) if buffer.size() >= bytes.len() as u64 => {
                queue.write_buffer(&buffer, 0, bytes);
                buffer
            }
            _ => {
                use egui_wgpu::wgpu::util::DeviceExt as _;
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("city instances"),
                    contents: bytes,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                })
            }
        };
        self.uploaded = Some((scene.clone(), buffer));
    }

    /// Uploads `streets` and rebuilds the bind group over it, unless it is
    /// the map already there.
    fn upload_streets(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        streets: &Arc<StreetMap>,
    ) {
        if self
            .streets
            .as_ref()
            .is_some_and(|(s, _)| Arc::ptr_eq(s, streets))
        {
            return;
        }
        use egui_wgpu::wgpu::util::DeviceExt as _;
        let texture = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("city streets"),
                size: wgpu::Extent3d {
                    width: streets.size[0],
                    height: streets.size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&streets.texels),
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.streets = Some((streets.clone(), view));
        self.surroundings = None;
    }

    fn surroundings(&mut self, device: &wgpu::Device) {
        let (Some((_, streets)), Some(t), None) =
            (&self.streets, &self.targets, &self.surroundings)
        else {
            return;
        };
        self.surroundings = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("city surroundings"),
            layout: &self.surroundings_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&self.shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.shadow_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(streets),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&t.ao),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&self.skins[0]),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&self.skins[1]),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::Sampler(&self.skin_sampler),
                },
            ],
        }));
    }

    fn resize(&mut self, device: &wgpu::Device, size: [u32; 2]) {
        if self.targets.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let texture = |label, size: [u32; 2], format, samples, sampled: bool| {
            let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
            if sampled {
                usage |= wgpu::TextureUsages::TEXTURE_BINDING;
            }
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let small = size.map(|v| (v / BLOOM_DIVISOR).max(1));
        let msaa = (self.samples > 1).then(|| texture("city msaa", size, HDR, self.samples, false));
        let hdr = texture("city hdr", size, HDR, 1, true);
        let depth = texture("city depth", size, DEPTH, self.samples, false);
        let bloom_a = texture("city bloom a", small, HDR, 1, true);
        let bloom_b = texture("city bloom b", small, HDR, 1, true);
        let half = size.map(|v| (v / AO_DIVISOR).max(1));
        let ao_depth = texture("city ao depth", half, DEPTH, 1, true);
        let ao_raw = texture("city ao raw", half, AO, 1, true);
        let ao = texture("city ao", half, AO, 1, true);
        let entry = |binding, view| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(view),
        };
        let ao_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("city ao"),
            layout: &self.ao_layout,
            entries: &[entry(0, &ao_depth)],
        });
        let ao_blur_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("city ao blur"),
            layout: &self.ao_blur_layout,
            entries: &[entry(0, &ao_depth), entry(1, &ao_raw)],
        });
        let group = |a: &wgpu::TextureView, b: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.post_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(a),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(b),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        };
        self.targets = Some(Targets {
            size,
            bright_group: group(&hdr, &hdr),
            blur_h_group: group(&bloom_a, &bloom_a),
            blur_v_group: group(&bloom_b, &bloom_b),
            composite_group: group(&hdr, &bloom_a),
            msaa,
            hdr,
            depth,
            bloom_a,
            bloom_b,
            ao_depth,
            ao_raw,
            ao,
            ao_group,
            ao_blur_group,
        });
        self.surroundings = None;
    }
}

/// The materials of `materials.rs` as two texture arrays: colour with
/// occlusion, and normal with roughness.
fn skins(device: &wgpu::Device, queue: &wgpu::Queue) -> [wgpu::TextureView; 2] {
    use egui_wgpu::wgpu::util::DeviceExt as _;
    let (color, detail) = materials::packed();
    let make = |label, format, data: &[u8]| {
        device
            .create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: materials::SIZE as u32,
                        height: materials::SIZE as u32,
                        depth_or_array_layers: Material::ALL.len() as u32,
                    },
                    mip_level_count: materials::MIPS,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                data,
            )
            .create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
    };
    [
        make(
            "city skin colour",
            wgpu::TextureFormat::Rgba8UnormSrgb,
            &color,
        ),
        make("city skin detail", wgpu::TextureFormat::Rgba8Unorm, &detail),
    ]
}

fn full_pass(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    group: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..1);
}

impl CallbackTrait for CityFrame {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(r) = resources.get_mut::<CityRenderer>() else {
            return Vec::new();
        };
        r.upload(device, queue, &self.scene);
        r.upload_streets(device, queue, &self.scene.streets);
        r.resize(device, self.size);
        r.surroundings(device);
        queue.write_buffer(&r.uniform, 0, bytemuck::bytes_of(&self.uniform));
        let (Some((_, instances)), Some(t), Some(surroundings)) =
            (&r.uploaded, &r.targets, &r.surroundings)
        else {
            return Vec::new();
        };
        let count = self.scene.instances.len() as u32;

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("city shadow"),
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &r.shadow_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&r.shadow);
            pass.set_bind_group(0, &r.frame_group, &[]);
            pass.set_vertex_buffer(0, instances.slice(..));
            pass.draw(0..36, 0..count);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("city ao depth"),
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.ao_depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&r.depth_only);
            pass.set_bind_group(0, &r.frame_group, &[]);
            pass.set_vertex_buffer(0, instances.slice(..));
            pass.draw(0..36, 0..count);
        }
        for (label, view, pipeline, group) in [
            ("city ao", &t.ao_raw, &r.ao, &t.ao_group),
            ("city ao blur", &t.ao, &r.ao_blur, &t.ao_blur_group),
        ] {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &r.frame_group, &[]);
            pass.set_bind_group(1, group, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let (view, resolve) = match &t.msaa {
                Some(msaa) => (msaa, Some(&t.hdr)),
                None => (&t.hdr, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("city"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: if resolve.is_some() {
                            wgpu::StoreOp::Discard
                        } else {
                            wgpu::StoreOp::Store
                        },
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &r.frame_group, &[]);
            pass.set_bind_group(1, surroundings, &[]);
            pass.set_pipeline(&r.sky);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&r.city);
            pass.set_vertex_buffer(0, instances.slice(..));
            pass.draw(0..36, 0..count);
        }
        full_pass(
            encoder,
            "city bright",
            &t.bloom_a,
            &r.bright,
            &t.bright_group,
        );
        full_pass(
            encoder,
            "city blur h",
            &t.bloom_b,
            &r.blur_h,
            &t.blur_h_group,
        );
        full_pass(
            encoder,
            "city blur v",
            &t.bloom_a,
            &r.blur_v,
            &t.blur_v_group,
        );
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &CallbackResources,
    ) {
        let Some(r) = resources.get::<CityRenderer>() else {
            return;
        };
        let Some(t) = &r.targets else {
            return;
        };
        pass.set_pipeline(&r.composite);
        pass.set_bind_group(0, &t.composite_group, &[]);
        pass.draw(0..3, 0..1);
    }
}
