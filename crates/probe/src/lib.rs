//! Header probe model, timecode math and colour mapping. No process or file I/O.

mod color;
mod model;
mod parse;
mod timecode;

pub use color::*;
pub use model::*;
pub use parse::{ParseError, parse_ffprobe};
pub use timecode::*;
