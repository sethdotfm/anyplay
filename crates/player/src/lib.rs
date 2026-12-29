//! libmpv wrapper for AnyPlay: core lifecycle, render context, transport, live open.

mod aids;
pub mod alpha;
pub mod captions;
pub mod color;
pub mod core;
pub mod events;
pub mod framing;
pub mod gop_ring;
pub mod live;
pub mod lut;
pub mod ndi;
pub mod options;
pub mod photo;
pub mod render;
pub mod scope_frame;
pub mod srt;
pub mod stream;
pub mod stream_cb;
pub(crate) mod sys;
pub mod tap;
pub mod transport;
pub mod video_info;

pub use aids::{AidLook, AidPass, source_step};
pub use alpha::{AlphaPass, Backdrop, Look};
pub use core::{Core, Error, ObserveFormat, Track, TrackKind};
pub use events::{EndReason, Event, LogLevel, LogLine, PropValue};
pub use gop_ring::{RingLink, RingRule, Screen};
pub use live::{Closed, LiveError, LiveEvent, LiveRequest, LiveSession, Permissions, Wanted};
pub use options::{AudioOut, Options, VideoOut};
pub use render::{GlLoader, RenderContext, SwFormat, Waker};
pub use scope_frame::{ScopeFrame, rgb_from_sw};
pub use tap::{
    INTEGRATED_LABEL_LIVE, INTEGRATED_LABEL_PLAYBACK, StreamFilter, TapError, TapSession, TapStats,
    audio_position, audio_tracks, integrated_label, watched_audio_position,
};
pub use transport::{Backend, ScrubMode, SeekCoalescer, Shuttle, Transport};
pub use video_info::{
    DROP_SETTLE_S, DisplaySettings, DropCounter, DroppedFrames, Fault, FaultTracker, SeekGate,
    VideoReport, Watched, read_video_info, watch_for_display,
};

/// True when this build links libmpv. Without it `Core::create` returns `Error::Unavailable`.
pub const LIBMPV_LINKED: bool = sys::LINKED;
