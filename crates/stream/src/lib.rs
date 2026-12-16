//! Network streams (SPEC 5.5): the URL model, passphrase masking, the recent list, and the
//! measures of a running stream (reconnect waits, dropouts, bit rate, packet loss).
//! Pure Rust with no native library, so `anyplay-ui` can use the types. The SRT receiver that
//! calls libsrt is in `anyplay-player`.

mod measure;
mod secret;
mod url;

pub use measure::{Backoff, BitRate, Dropouts, LossWindow};
pub use secret::Passphrase;
pub use url::{
    DEFAULT_SRT_LATENCY_MS, MAX_SRT_LATENCY_MS, Protocol, RecentUrls, RtspTransport, SrtMode,
    StreamError, StreamSpec,
};
