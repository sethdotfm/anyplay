//! AJA cards through the NTV2 SDK (`libajantv2`, MIT), linked in process. A card layer seam keeps
//! the SDK out of the fast group: `NoDriver` is the default, `Fake` is for tests, and the real
//! layer is there when the `anyplay_aja` library that the deps scripts build loads at run time.

use anyplay_probe::Timecode;
use std::collections::HashMap;
use std::sync::Mutex;

mod ntv2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeInfo {
    /// The SDK's name of the video format, for logs.
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub interlaced: bool,
}

impl ModeInfo {
    pub fn fps(&self) -> f64 {
        f64::from(self.fps_num) / f64::from(self.fps_den.max(1))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardInfo {
    /// Stable across plug cycles and slot changes, unlike the scanner index.
    pub serial: String,
    pub name: String,
    /// SDI and HDMI inputs. ST 2110 streams of IP cards are not counted (later).
    pub inputs: u32,
    pub modes: Vec<ModeInfo>,
    /// Embedded audio channels of one audio system.
    pub audio_channels: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listing {
    /// No AJA driver on this computer, so the SDK sees no card.
    NoDriver,
    Cards(Vec<CardInfo>),
}

impl Listing {
    pub fn cards(&self) -> &[CardInfo] {
        match self {
            Listing::NoDriver => &[],
            Listing::Cards(c) => c,
        }
    }
}

/// The three words of an SMPTE RP 188 timecode as the SDK reads them from an SDI input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rp188 {
    pub dbb: u32,
    /// Frames and seconds, BCD with the binary groups between.
    pub lo: u32,
    /// Minutes and hours, BCD with the binary groups between.
    pub hi: u32,
}

impl Rp188 {
    /// The SDK's value for "no timecode on this input".
    pub const NONE: Rp188 = Rp188 {
        dbb: u32::MAX,
        lo: u32::MAX,
        hi: u32::MAX,
    };

    /// The timecode, or `None` when the input carries none or the digits are not BCD.
    pub fn timecode(self) -> Option<Timecode> {
        if self == Self::NONE {
            return None;
        }
        // SMPTE 12M bit layout: units in the low nibble, tens above the user bits.
        let digit = |word: u32, shift: u32, bits: u32| (word >> shift) & ((1 << bits) - 1);
        let bcd = |word: u32, units: u32, tens: u32, tens_bits: u32| {
            let (u, t) = (digit(word, units, 4), digit(word, tens, tens_bits));
            (u <= 9).then_some(t * 10 + u)
        };
        let tc = Timecode {
            frames: bcd(self.lo, 0, 8, 2)?,
            seconds: bcd(self.lo, 16, 24, 3)?,
            minutes: bcd(self.hi, 0, 8, 3)?,
            hours: bcd(self.hi, 16, 24, 2)?,
            drop_frame: self.lo & (1 << 10) != 0,
        };
        (tc.seconds < 60 && tc.minutes < 60 && tc.hours < 24).then_some(tc)
    }
}

/// What AnyPlay asks of the cards.
pub trait CardLayer: Send + Sync {
    fn list(&self) -> Listing;
    /// The latest RP 188 of an input, counted from 0. `None` when there is none.
    fn rp188(&self, serial: &str, input: u32) -> Option<Rp188>;
}

/// The layer of a build without `libajantv2`. It lists nothing.
pub struct NoDriver;

impl CardLayer for NoDriver {
    fn list(&self) -> Listing {
        Listing::NoDriver
    }

    fn rp188(&self, _: &str, _: u32) -> Option<Rp188> {
        None
    }
}

/// A layer in memory, for tests.
#[derive(Default)]
pub struct Fake {
    pub driver: bool,
    pub cards: Vec<CardInfo>,
    rp188: Mutex<HashMap<(String, u32), Rp188>>,
}

impl Fake {
    pub fn with_cards(cards: Vec<CardInfo>) -> Self {
        Self {
            driver: true,
            cards,
            rp188: Mutex::default(),
        }
    }

    pub fn set_rp188(&self, serial: &str, input: u32, value: Rp188) {
        if let Ok(mut m) = self.rp188.lock() {
            m.insert((serial.to_owned(), input), value);
        }
    }
}

impl CardLayer for Fake {
    fn list(&self) -> Listing {
        if self.driver {
            Listing::Cards(self.cards.clone())
        } else {
            Listing::NoDriver
        }
    }

    fn rp188(&self, serial: &str, input: u32) -> Option<Rp188> {
        self.rp188
            .lock()
            .ok()?
            .get(&(serial.to_owned(), input))
            .copied()
    }
}

/// The SDK layer when the `anyplay_aja` library loads, otherwise `NoDriver`.
pub fn system_layer() -> Box<dyn CardLayer> {
    match ntv2::Ntv2::load() {
        Some(layer) => Box::new(layer),
        None => Box::new(NoDriver),
    }
}

/// True when the `anyplay_aja` library (and so `libajantv2`) loaded.
pub fn has_sdk() -> bool {
    ntv2::Ntv2::load().is_some()
}

/// The seam for the live clock (ticket 109). Same shape as DeckLink's (ticket 113).
pub trait LiveClock {
    fn set_source_timecode(&mut self, tc: Timecode);
}

/// Gives the input's RP 188 to `clock`. Returns false and leaves the clock alone when the source
/// carries none, so the clock of ticket 109 keeps running.
pub fn feed_live_clock(
    layer: &dyn CardLayer,
    serial: &str,
    input: u32,
    clock: &mut impl LiveClock,
) -> bool {
    match layer.rp188(serial, input).and_then(Rp188::timecode) {
        Some(tc) => {
            clock.set_source_timecode(tc);
            true
        }
        None => false,
    }
}
