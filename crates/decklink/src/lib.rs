//! Client side of the DeckLink helper program. See ADR 0013.
//! AnyPlay never links the Blackmagic SDK. It talks to `anyplay-decklink` over a pipe.

pub mod helper;
pub mod install;
pub mod protocol;
