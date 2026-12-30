//! The parts of `crates/meters` that are plain math, from the same source files. The whole crate
//! does not build for the web: its scan starts child processes and its reader opens a socket.

#[path = "../../../crates/meters/src/graph.rs"]
pub mod graph;
#[path = "../../../crates/meters/src/model.rs"]
pub mod model;
#[path = "../../../crates/meters/src/parse.rs"]
pub mod parse;
#[path = "../../../crates/meters/src/range.rs"]
pub mod range;
#[path = "../../../crates/meters/src/targets.rs"]
pub mod targets;
