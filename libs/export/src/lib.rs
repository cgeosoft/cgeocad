#![forbid(unsafe_code)]
//! Export formats: binary STL, 3MF, multicolor 3MF and STEP. The writers
//! give bytes or text. No I/O. `read_3mf` reads the meshes of a 3MF file.

mod formats;
pub mod parts;
mod read3mf;

pub use formats::*;
pub use read3mf::{Read3mf, read_3mf};
