//! libmpv wrapper for AnyPlay: core lifecycle, render context, transport, live open.

pub mod core;
pub mod events;
pub mod options;
pub mod render;
pub(crate) mod sys;

pub use core::{Core, Error, ObserveFormat, Track, TrackKind};
pub use events::{EndReason, Event, LogLevel, LogLine, PropValue};
pub use options::{AudioOut, Options, VideoOut};
pub use render::{GlLoader, RenderContext, SwFormat, Waker};

/// True when this build links libmpv. Without it `Core::create` returns `Error::Unavailable`.
pub const LIBMPV_LINKED: bool = sys::LINKED;
