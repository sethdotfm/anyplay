use std::collections::VecDeque;
use std::time::Duration;

/// The live clock is the local time of day, so it starts again at 0 at midnight.
const DAY_S: f64 = 86_400.0;

/// Seconds from `from` to `to` on the live clock. A step back of more than half a day is
/// midnight; a smaller one is a clock that was set back, and stays negative.
fn elapsed(from: f64, to: f64) -> f64 {
    let d = to - from;
    if d < -DAY_S / 2.0 { d + DAY_S } else { d }
}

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
/// while the signal is still away. An end after midnight is more than a day, so it stays after
/// its start.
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
            last.1 = Some(last.0 + elapsed(last.0, at).max(0.0));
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
            .is_some_and(|(t, _)| !(0.0..=RATE_WINDOW_S * 2.0).contains(&elapsed(*t, at)))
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
            .filter(|(t, _)| (0.0..=RATE_WINDOW_S).contains(&elapsed(*t, now)))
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
        while self.samples.len() > 1
            && (elapsed(self.samples[1].0, at) >= LOSS_WINDOW_S
                || elapsed(self.samples[0].0, at) < 0.0)
        {
            self.samples.pop_front();
        }
    }

    pub fn recent_loss(&self, now: f64) -> bool {
        let baseline = self
            .samples
            .iter()
            .rev()
            .find(|(t, _)| elapsed(*t, now) >= LOSS_WINDOW_S)
            .or(self.samples.front());
        match (baseline, self.samples.back()) {
            (Some((_, from)), Some((_, to))) => to > from,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The live clock is the time of day, so it starts again at 0 at midnight.
    #[test]
    fn the_windows_stay_short_after_midnight() {
        let mut rate = BitRate::default();
        let mut loss = LossWindow::default();
        // One minute at 60 samples a second, half of it on each side of midnight.
        for i in 0..3600 {
            let at = (86_370.0 + f64::from(i) / 60.0) % 86_400.0;
            rate.add(at, 1000);
            loss.sample(at, 0);
        }
        let bps = rate.bits_per_second(30.0 - 1.0 / 60.0).unwrap();
        assert!((470_000..=490_000).contains(&bps), "{bps}");
        assert!(rate.samples.len() <= 130, "{} rates", rate.samples.len());
        assert!(loss.samples.len() <= 610, "{} losses", loss.samples.len());
    }

    #[test]
    fn the_measures_run_on_over_midnight() {
        let mut rate = BitRate::default();
        rate.add(86_399.5, 1000);
        rate.add(0.25, 1000);
        assert_eq!(rate.bits_per_second(0.25), Some(16_000));

        let mut loss = LossWindow::default();
        loss.sample(86_397.0, 0);
        loss.sample(86_399.0, 4);
        loss.sample(3.0, 4);
        assert!(loss.recent_loss(3.0));
        loss.sample(10.0, 4);
        assert!(!loss.recent_loss(10.0));
    }

    #[test]
    fn a_clock_that_is_set_back_does_not_make_a_long_dropout() {
        let mut d = Dropouts::default();
        d.lost(7200.0);
        d.back(3605.0);
        assert_eq!(d.ranges(), [(7200.0, Some(7200.0))]);
    }
}
