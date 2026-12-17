use std::collections::VecDeque;
use std::time::Duration;

/// Waits between reconnect tries: 1, 2 and 4 s, then every 8 s. Short first waits catch a
/// sender restart; the cap keeps a long outage from hammering the sender.
#[derive(Clone, Debug, Default)]
pub struct Backoff {
    tries: u32,
}

const WAITS_S: [u64; 4] = [1, 2, 4, 8];

impl Backoff {
    pub fn next_wait(&mut self) -> Duration {
        let i = (self.tries as usize).min(WAITS_S.len() - 1);
        self.tries = self.tries.saturating_add(1);
        Duration::from_secs(WAITS_S[i])
    }

    /// After a connection that delivered frames.
    pub fn reset(&mut self) {
        self.tries = 0;
    }
}

/// The NO SIGNAL ranges of one stream session, in live clock seconds. The last one has no end
/// while the signal is still away.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dropouts {
    ranges: Vec<(f64, Option<f64>)>,
}

impl Dropouts {
    /// The signal went away. A loss during a dropout is the same dropout.
    pub fn lost(&mut self, at: f64) {
        if self.current().is_none() {
            self.ranges.push((at, None));
        }
    }

    /// The first frame after a dropout.
    pub fn back(&mut self, at: f64) {
        if let Some(last) = self.ranges.last_mut()
            && last.1.is_none()
        {
            last.1 = Some(at.max(last.0));
        }
    }

    /// Start of the dropout that is still running.
    pub fn current(&self) -> Option<f64> {
        self.ranges.last().filter(|r| r.1.is_none()).map(|r| r.0)
    }

    pub fn ranges(&self) -> &[(f64, Option<f64>)] {
        &self.ranges
    }

    pub fn clear(&mut self) {
        self.ranges.clear();
    }
}

/// Bytes received, as bits per second over the last second.
#[derive(Clone, Debug, Default)]
pub struct BitRate {
    samples: VecDeque<(f64, u64)>,
    seen: bool,
}

const RATE_WINDOW_S: f64 = 1.0;

impl BitRate {
    pub fn add(&mut self, at: f64, bytes: u64) {
        self.seen = true;
        self.samples.push_back((at, bytes));
        while self
            .samples
            .front()
            .is_some_and(|(t, _)| *t < at - RATE_WINDOW_S * 2.0)
        {
            self.samples.pop_front();
        }
    }

    /// `None` before the first byte.
    pub fn bits_per_second(&self, now: f64) -> Option<u64> {
        if !self.seen {
            return None;
        }
        let bytes: u64 = self
            .samples
            .iter()
            .filter(|(t, _)| *t >= now - RATE_WINDOW_S && *t <= now)
            .map(|(_, b)| b)
            .sum();
        Some((bytes as f64 * 8.0 / RATE_WINDOW_S).round() as u64)
    }
}

/// Whether the SRT loss counter rose in the last 10 s: the LOSS caution of the fact strip.
#[derive(Clone, Debug, Default)]
pub struct LossWindow {
    samples: VecDeque<(f64, u64)>,
}

const LOSS_WINDOW_S: f64 = 10.0;

impl LossWindow {
    /// `total_lost` is the counter since the connection started.
    pub fn sample(&mut self, at: f64, total_lost: u64) {
        self.samples.push_back((at, total_lost));
        // Keep one sample at or before the window start as the baseline.
        while self.samples.len() > 1 && self.samples[1].0 <= at - LOSS_WINDOW_S {
            self.samples.pop_front();
        }
    }

    pub fn recent_loss(&self, now: f64) -> bool {
        let start = now - LOSS_WINDOW_S;
        let baseline = self
            .samples
            .iter()
            .rev()
            .find(|(t, _)| *t <= start)
            .or(self.samples.front());
        match (baseline, self.samples.back()) {
            (Some((_, from)), Some((_, to))) => to > from,
            _ => false,
        }
    }
}
