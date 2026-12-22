//! Word files. Paragraphs that were not edited are written back exactly as they were read.
pub mod read;
pub mod write;
pub use read::read;
pub use write::write;
/// DIPs per twip and per EMU.
pub const TW: f32 = 1. / 15.;
pub const EMU: f32 = 1. / 9525.;
/// Named highlight colours.
pub const HIGHLIGHTS: [(&str, u32); 15] = [
    ("yellow", 0xFFFF00),
    ("green", 0x00FF00),
    ("cyan", 0x00FFFF),
    ("magenta", 0xFF00FF),
    ("blue", 0x0000FF),
    ("red", 0xFF0000),
    ("darkBlue", 0x00008B),
    ("darkCyan", 0x008B8B),
    ("darkGreen", 0x006400),
    ("darkMagenta", 0x8B008B),
    ("darkRed", 0x8B0000),
    ("darkYellow", 0x808000),
    ("darkGray", 0xA9A9A9),
    ("lightGray", 0xD3D3D3),
    ("black", 0x000000),
];
#[cfg(test)]
pub mod tests;
