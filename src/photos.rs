//! Handing folders of images to LightPhotos.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::tree::{Kind, NodeId, Tree, extension_of};

const IMAGE_EXTS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff", "heic", "heif", "webp", "avif", "dng",
    "cr2", "cr3", "nef", "arw", "raf", "orf", "rw2", "pef", "srw",
];

pub fn is_image(name: &str) -> bool {
    IMAGE_EXTS.contains(&extension_of(name).as_str())
}

/// Whether most of the files directly in `dir` that are still on disk are images.
pub fn mostly_images(tree: &Tree, dir: NodeId) -> bool {
    let (mut files, mut images) = (0usize, 0usize);
    for c in tree.children(dir) {
        let node = tree.node(c);
        if matches!(node.kind, Kind::File { .. }) && node.size > 0 {
            files += 1;
            images += usize::from(is_image(&node.name));
        }
    }
    images * 2 > files
}

/// LightPhotos.app in the system or user Applications folder.
pub fn find_app() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    [
        Some(PathBuf::from("/Applications")),
        home.map(|h| h.join("Applications")),
    ]
    .into_iter()
    .flatten()
    .map(|dir| dir.join("LightPhotos.app"))
    .find(|app| app.is_dir())
}

pub fn open(app: &Path, folder: &Path) -> std::io::Result<()> {
    Command::new("open")
        .arg("-a")
        .arg(app)
        .arg(folder)
        .spawn()
        .map(drop)
}
