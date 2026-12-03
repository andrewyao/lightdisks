//! Draws the city on the GPU: a shadow map from the low sun, the sky and
//! buildings into a multisampled HDR target, a glow from what shines brightest,
//! and a tonemapped copy into egui's own pass.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use eframe::egui;
use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, ScreenDescriptor, wgpu};

use crate::city::{self, Block, Part, Projection, Vec3};
use crate::color::Rgb;
use crate::layout::Rect;

const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SHADOW_SIZE: u32 = 2048;
/// The glow is blurred at this fraction of the panel's size.
const BLOOM_DIVISOR: u32 = 4;
/// The shader's material number for the ground.
const GROUND: u32 = 7;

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
}

impl Scene {
    pub fn new(blocks: &[Block], parts: &[Part], world: Rect) -> Scene {
        let scale = world.w.max(world.h);
        let mut instances: Vec<Instance> = parts
            .iter()
            .map(|p| {
                let b = &blocks[p.block];
                Instance {
                    min: p.min,
                    material: p.material.id(),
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
    shadow_group: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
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
            source: wgpu::ShaderSource::Wgsl(include_str!("city.wgsl").into()),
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
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("city shadow"),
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
            ],
        });
        let shadow_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("city shadow"),
            layout: &shadow_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
            ],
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
        let scene_layout = layout(&[&frame_layout, &shadow_layout]);
        let shadow_only = layout(&[&frame_layout]);
        let post = layout(&[&post_layout]);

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
                buffers: &[Some(instances)],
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
            shadow_group,
            shadow_view,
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
        });
    }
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
        r.resize(device, self.size);
        queue.write_buffer(&r.uniform, 0, bytemuck::bytes_of(&self.uniform));
        let (Some((_, instances)), Some(t)) = (&r.uploaded, &r.targets) else {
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
            pass.set_bind_group(1, &r.shadow_group, &[]);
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
