//! Header probe model, timecode math and colour mapping. No process or file I/O.

mod model;
mod parse;

pub use model::*;
pub use parse::{ParseError, parse_ffprobe};
