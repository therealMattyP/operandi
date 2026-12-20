//! Operandi's paintable images (3D painting stage 1, PNT-01..39 and
//! PNT-300..309): pixel buffers at their own depth, the image commands'
//! pixel work (invert, clear, resize, flatten) and reading and writing
//! image files, Photoshop documents included.
//!
//! Nothing here knows about scenes or the shader tree; `operandi-core`'s
//! `paint` module ties images to them. Painting is always built in
//! (the maintainer, 2026-12-11).
pub mod blend;
pub mod image;
pub mod io;
pub mod psd;
pub mod tile;

pub use blend::{Blend, Source, composite};
pub use image::{
    DEFAULT_SIZE, Depth, Format, Layout, MAX_SIZE, MIN_SIZE, PaintImage, Pixels, Result,
    SQUARE_POW2_NOTE, Samples, check_side, is_square_pow2,
};
pub use io::FileType;
