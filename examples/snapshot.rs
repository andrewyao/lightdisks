//! Renders the 3D city of a folder to a PNG without a window, through the
//! same pipelines the app uses.
//!
//! cargo run --release --example snapshot -- <folder> <out.png> [yaw pitch zoom]

use std::ops::ControlFlow;
use std::sync::Arc;

use eframe::egui;
use eframe::egui_wgpu::{self, CallbackTrait, ScreenDescriptor, wgpu};
use lightdisks::city::{self, Camera, Projection};
use lightdisks::hidden::Hidden;
use lightdisks::layout::{self, Rect};
use lightdisks::render3d::{self, Scene};
use lightdisks::scan;
use lightdisks::tree::Tree;

const SIZE: [u32; 2] = [1600, 1000];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (folder, out) = (&args[0], &args[1]);
    let num = |i: usize, default: f32| args.get(i).map_or(default, |s| s.parse().unwrap());
    let camera = Camera {
        yaw: num(2, Camera::default().yaw),
        pitch: num(3, Camera::default().pitch),
        zoom: num(4, 1.0),
        pan: [num(5, 0.0), num(6, 0.0)],
    };

    let tree = scan::scan(std::path::Path::new(folder), |_| ControlFlow::Continue(())).unwrap();
    let hidden = Hidden::default();
    let world = Rect {
        x: 0.0,
        y: 0.0,
        w: SIZE[0] as f32 / 2.0,
        h: SIZE[1] as f32 / 2.0,
    };
    let tiles = layout::folders(&tree, &hidden, Tree::ROOT, world, 2, 3.0);
    let fills: Vec<_> = (0..tiles.len())
        .map(|i| {
            let h = city::hash(i, 9);
            [
                80 + (h % 120) as u8,
                80 + (h / 120 % 120) as u8,
                80 + (h / 14400 % 120) as u8,
            ]
        })
        .collect();
    let stats = city::stats(&tree, &hidden);
    let scale = world.w.max(world.h);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let blocks = city::build(&tree, &stats, &tiles, &fills, scale, now);
    let parts = city::massing(&blocks, scale);
    let started = std::time::Instant::now();
    let streets = Arc::new(city::StreetMap::new(&blocks, world, city::STREET_TEXELS));
    println!("street map: {:?}", started.elapsed());
    let scene = Arc::new(Scene::new(&blocks, &parts, world, streets, true));

    let instance = wgpu::Instance::default();
    let state = pollster::block_on(egui_wgpu::RenderState::create(
        &Default::default(),
        &instance,
        None,
        Default::default(),
    ))
    .unwrap();
    render3d::install(&state);
    let projection = Projection::new(&camera, world, [0.0, 0.0, SIZE[0] as f32, SIZE[1] as f32]);
    let frame = render3d::frame(&scene, &projection, world, None, None, SIZE);

    let device = &state.device;
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("snapshot"),
        size: wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: state.target_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    let screen = ScreenDescriptor {
        size_in_pixels: SIZE,
        pixels_per_point: 1.0,
    };
    {
        let mut renderer = state.renderer.write();
        frame.prepare(
            device,
            &state.queue,
            &screen,
            &mut encoder,
            &mut renderer.callback_resources,
        );
    }
    {
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("snapshot"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        let mut pass = pass.forget_lifetime();
        let rect =
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(SIZE[0] as f32, SIZE[1] as f32));
        let info = egui::PaintCallbackInfo {
            viewport: rect,
            clip_rect: rect,
            pixels_per_point: 1.0,
            screen_size_px: SIZE,
        };
        let renderer = state.renderer.read();
        frame.paint(info, &mut pass, &renderer.callback_resources);
    }
    let row = (SIZE[0] * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (row * SIZE[1]) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
            depth_or_array_layers: 1,
        },
    );
    state.queue.submit([encoder.finish()]);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buffer.slice(..).get_mapped_range().unwrap();
    let bgra = matches!(
        state.target_format,
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
    );
    let mut pixels = Vec::with_capacity((SIZE[0] * SIZE[1] * 4) as usize);
    for y in 0..SIZE[1] {
        let start = (y * row) as usize;
        for px in data[start..start + SIZE[0] as usize * 4].chunks(4) {
            if bgra {
                pixels.extend([px[2], px[1], px[0], 255]);
            } else {
                pixels.extend([px[0], px[1], px[2], 255]);
            }
        }
    }
    let file = std::fs::File::create(out).unwrap();
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), SIZE[0], SIZE[1]);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&pixels)
        .unwrap();
    println!("{out}: {} blocks, {} parts", blocks.len(), parts.len());
}
