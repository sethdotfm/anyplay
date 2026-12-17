//! The control pipe of ADR 0013: one JSON object for each line, and the shared memory header.

use serde::{Deserialize, Serialize};

/// Longer lines are a protocol error. Keeps a runaway helper from filling memory.
pub const MAX_LINE: usize = 64 * 1024;

pub const PROTOCOL_VERSION: Version = Version { major: 1, minor: 0 };

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
}

impl Version {
    /// Minor versions add optional things, so only the major number must match.
    pub fn accepts(self, other: Version) -> bool {
        self.major == other.major
    }

    /// The reason in plain words for the settings row.
    pub fn check(self, other: Version) -> Result<(), String> {
        if self.accepts(other) {
            Ok(())
        } else {
            Err(format!(
                "The plugin uses protocol {} and AnyPlay needs protocol {}. Install the plugin again.",
                other.major, self.major
            ))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeInfo {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    #[serde(default)]
    pub interlaced: bool,
}

impl ModeInfo {
    pub fn fps(&self) -> f64 {
        f64::from(self.fps_num) / f64::from(self.fps_den.max(1))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub input: bool,
    pub output: bool,
    /// The card can send key and fill on two outputs.
    #[serde(default)]
    pub key_fill: bool,
    pub modes: Vec<ModeInfo>,
    pub audio_channels: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shm {
    pub name: String,
    pub size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Input,
    Output,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Idle,
    Running,
    NoSignal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    NoDriver,
    NoDevice,
    BadMode,
    InUse,
    Io,
    Internal,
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
        /// Set by the helper: Blackmagic Desktop Video is installed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        driver: Option<bool>,
    },
    ListDevices,
    Devices {
        devices: Vec<DeviceInfo>,
    },
    OpenInput {
        device: String,
        mode: String,
        audio_channels: u32,
    },
    OpenOutput {
        device: String,
        mode: String,
        key_fill: bool,
    },
    Opened {
        role: Role,
        shm: Shm,
        width: u32,
        height: u32,
        fps_num: u32,
        fps_den: u32,
        audio_channels: u32,
        sample_rate: u32,
    },
    SetMode {
        mode: String,
    },
    Start,
    Stop,
    Status {
        state: State,
        dropped: u64,
    },
    Timecode {
        hours: u32,
        minutes: u32,
        seconds: u32,
        frames: u32,
        drop_frame: bool,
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

pub const SHM_HEADER_LEN: usize = 64;
const SHM_MAGIC: &[u8; 4] = b"APDL";
const SHM_LAYOUT: u32 = 1;

/// The header at the start of the shared memory. All numbers are little-endian.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShmHeader {
    pub slots: u32,
    pub picture_bytes: u32,
    pub audio_bytes: u32,
    pub audio_channels: u32,
    /// Slots that the writer completed.
    pub written: u64,
    /// Slots that the reader took.
    pub read: u64,
    pub dropped: u64,
}

impl ShmHeader {
    pub fn to_bytes(&self) -> [u8; SHM_HEADER_LEN] {
        let mut b = [0u8; SHM_HEADER_LEN];
        b[..4].copy_from_slice(SHM_MAGIC);
        b[4..8].copy_from_slice(&SHM_LAYOUT.to_le_bytes());
        b[8..12].copy_from_slice(&self.slots.to_le_bytes());
        b[12..16].copy_from_slice(&self.picture_bytes.to_le_bytes());
        b[16..20].copy_from_slice(&self.audio_bytes.to_le_bytes());
        b[20..24].copy_from_slice(&self.audio_channels.to_le_bytes());
        b[24..32].copy_from_slice(&self.written.to_le_bytes());
        b[32..40].copy_from_slice(&self.read.to_le_bytes());
        b[40..48].copy_from_slice(&self.dropped.to_le_bytes());
        b
    }

    pub fn from_bytes(b: &[u8]) -> Result<Self, String> {
        if b.len() < SHM_HEADER_LEN {
            return Err("shared memory header is too short".into());
        }
        if &b[..4] != SHM_MAGIC {
            return Err("shared memory has the wrong magic".into());
        }
        let u32_at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        let u64_at = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
        if u32_at(4) != SHM_LAYOUT {
            return Err(format!(
                "shared memory layout {} is not {SHM_LAYOUT}",
                u32_at(4)
            ));
        }
        Ok(Self {
            slots: u32_at(8),
            picture_bytes: u32_at(12),
            audio_bytes: u32_at(16),
            audio_channels: u32_at(20),
            written: u64_at(24),
            read: u64_at(32),
            dropped: u64_at(40),
        })
    }

    /// The slot counter to read next, or `None` when the reader is caught up. A reader that is
    /// more than `slots` behind jumps to the newest slot.
    pub fn next_slot(&self) -> Option<u64> {
        if self.slots == 0 || self.read >= self.written {
            return None;
        }
        if self.written - self.read > u64::from(self.slots) {
            Some(self.written - 1)
        } else {
            Some(self.read)
        }
    }

    /// Slots lost by the jump of `next_slot`.
    pub fn dropped_if_skipped(&self) -> u64 {
        self.next_slot().map_or(0, |n| n - self.read)
    }

    /// Byte offset of the slot for counter `n`, from the start of the area.
    pub fn slot_offset(&self, n: u64) -> u64 {
        let size = u64::from(self.picture_bytes) + u64::from(self.audio_bytes);
        SHM_HEADER_LEN as u64 + (n % u64::from(self.slots.max(1))) * size
    }
}
