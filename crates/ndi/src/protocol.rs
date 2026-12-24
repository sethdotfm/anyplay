//! The NDI messages. The framing (one JSON object for each line), the version rule, the shared
//! memory header and the error codes are those of the DeckLink helper (ADR 0013).

use serde::{Deserialize, Serialize};

pub use anyplay_decklink_client::protocol::{
    ErrorCode, MAX_LINE, SHM_HEADER_LEN, Shm, ShmHeader, State, Version,
};

/// The NDI helper's own protocol. It moves apart from DeckLink's when either one changes.
pub const PROTOCOL_VERSION: Version = Version { major: 1, minor: 1 };

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceInfo {
    /// The NDI name, `HOST (SOURCE)`. Unique on the network, so it is the id.
    pub name: String,
    /// Where discovery found it. For logs only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl SourceInfo {
    /// The computer that sends: the part before ` (`.
    pub fn host(&self) -> &str {
        self.split().map_or(&self.name, |(h, _)| h)
    }

    /// The source on that computer: the part inside the outer brackets.
    pub fn source(&self) -> &str {
        self.split().map_or(&self.name, |(_, s)| s)
    }

    fn split(&self) -> Option<(&str, &str)> {
        let (host, rest) = self.name.split_once(" (")?;
        Some((host, rest.strip_suffix(')')?))
    }
}

/// Full NDI (SpeedHQ) or NDI HX (H.264 or HEVC).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Codec {
    Full,
    Hx,
}

/// The receive bandwidth that the helper asked the sender for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bandwidth {
    Highest,
    Lowest,
}

/// What the source sends now. NDI has no mode list: the sender sets it and may change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Format {
    pub codec: Codec,
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub progressive: bool,
    pub audio_channels: u32,
    pub sample_rate: u32,
    pub bandwidth: Bandwidth,
}

impl Format {
    pub fn fps(&self) -> f64 {
        f64::from(self.fps_num) / f64::from(self.fps_den.max(1))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    Hello {
        version: Version,
        /// Set by the helper.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        helper: Option<String>,
        /// Set by AnyPlay.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app: Option<String>,
        /// Set by the helper: the NDI runtime loaded.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        runtime: Option<bool>,
    },
    ListSources,
    Sources {
        sources: Vec<SourceInfo>,
    },
    OpenSource {
        name: String,
        bandwidth: Bandwidth,
    },
    Opened {
        shm: Shm,
        format: Format,
    },
    /// The source changed its size, rate or codec. Pictures now go to `shm` (absent from 1.0).
    Format {
        format: Format,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shm: Option<Shm>,
    },
    /// The NDI timecode of the latest frame, in 100 ns ticks. See `timecode`.
    Timecode {
        ticks: i64,
    },
    Status {
        state: State,
        dropped: u64,
    },
    Error {
        code: ErrorCode,
        reason: String,
    },
    Close,
    Bye,
    /// A type from a newer minor version. The receiver skips it.
    #[serde(other)]
    Unknown,
}

/// One line with its newline.
pub fn encode(message: &Message) -> String {
    let mut line = serde_json::to_string(message).expect("a message is always valid JSON");
    line.push('\n');
    line
}

pub fn decode(line: &str) -> Result<Message, String> {
    if line.len() > MAX_LINE {
        return Err(format!("line over {MAX_LINE} bytes"));
    }
    serde_json::from_str(line.trim_end()).map_err(|e| e.to_string())
}
