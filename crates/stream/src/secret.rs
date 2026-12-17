use std::fmt;

/// An SRT passphrase. Debug and Display print a fixed mask, so a log line, a crash log or a
/// panic message that formats a stream never holds it. Only `expose` gives the text, for libsrt.
#[derive(Clone, PartialEq, Eq)]
pub struct Passphrase(String);

/// The same length for every passphrase, so the mask says nothing about it.
const MASK: &str = "••••••••";

/// SRT takes 10 to 79 characters (`SRTO_PASSPHRASE`).
pub const PASSPHRASE_CHARS: std::ops::RangeInclusive<usize> = 10..=79;

impl Passphrase {
    /// `None` when SRT would refuse it.
    pub fn new(text: impl Into<String>) -> Option<Passphrase> {
        let text = text.into();
        PASSPHRASE_CHARS
            .contains(&text.chars().count())
            .then_some(Passphrase(text))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn masked(&self) -> &'static str {
        MASK
    }
}

impl fmt::Debug for Passphrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Passphrase({MASK})")
    }
}

impl fmt::Display for Passphrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(MASK)
    }
}

impl Drop for Passphrase {
    fn drop(&mut self) {
        // Best effort, so the text does not stay in freed memory for a crash dump to find.
        let len = self.0.len();
        self.0.clear();
        self.0.extend(std::iter::repeat_n('\0', len));
        self.0.clear();
    }
}
