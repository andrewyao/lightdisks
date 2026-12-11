//! Writes the city's materials out as images: for each, its colour, normal,
//! roughness and ambient occlusion maps, a sheet of them all and a board
//! of the colours.
//!
//! cargo run --release --example materials -- <folder>

use lightdisks::materials::{self, Material, SIZE};

fn save(path: &std::path::Path, width: usize, height: usize, color: png::ColorType, data: &[u8]) {
    let file = std::fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(data)
        .unwrap();
}

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or("materials".into()));
    std::fs::create_dir_all(&dir).unwrap();
    // A sheet: one row per material, its four maps across.
    let (w, h) = (SIZE * 4, SIZE * Material::ALL.len());
    let mut sheet = vec![0u8; w * h * 3];
    // And a swatch board of just the colours, five across.
    let (bw, bh) = (SIZE * 5, SIZE * Material::ALL.len().div_ceil(5));
    let mut board = vec![0u8; bw * bh * 3];
    for (row, &m) in Material::ALL.iter().enumerate() {
        let maps = materials::generate(m);
        let gray = |g: &[u8]| g.iter().flat_map(|&v| [v, v, v]).collect::<Vec<u8>>();
        let rgb = [
            ("color", maps.color.concat()),
            ("normal", maps.normal.concat()),
            ("roughness", gray(&maps.roughness)),
            ("ao", gray(&maps.ao)),
        ];
        for (col, (kind, data)) in rgb.iter().enumerate() {
            save(
                &dir.join(format!("{}_{kind}.png", m.name())),
                SIZE,
                SIZE,
                png::ColorType::Rgb,
                data,
            );
            for y in 0..SIZE {
                let at = ((row * SIZE + y) * w + col * SIZE) * 3;
                sheet[at..at + SIZE * 3].copy_from_slice(&data[y * SIZE * 3..(y + 1) * SIZE * 3]);
            }
        }
        let (bx, by) = (row % 5 * SIZE, row / 5 * SIZE);
        for y in 0..SIZE {
            let at = ((by + y) * bw + bx) * 3;
            board[at..at + SIZE * 3].copy_from_slice(&rgb[0].1[y * SIZE * 3..(y + 1) * SIZE * 3]);
        }
        println!("{}", m.name());
    }
    save(&dir.join("sheet.png"), w, h, png::ColorType::Rgb, &sheet);
    save(&dir.join("board.png"), bw, bh, png::ColorType::Rgb, &board);
}
