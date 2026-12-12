pub mod age;
pub mod app;
pub mod city;
pub mod color;
pub mod hidden;
pub mod i18n;
pub mod layout;
pub mod materials;
pub mod menubar;
pub mod photos;
pub mod render;
pub mod render3d;
pub mod scan;
pub mod tree;
pub mod volumes;
pub mod watch;

pub fn human_size(bytes: u64) -> String {
    bytesize::ByteSize(bytes).display().iec().to_string()
}
