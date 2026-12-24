//! Client side of the NDI helper program. AnyPlay never links the NDI SDK: it talks to
//! `anyplay-ndi` over the pipe of ADR 0013, with the NDI messages of this crate.

pub mod helper;
pub mod install;
pub mod protocol;
pub mod shm;
pub mod timecode;
