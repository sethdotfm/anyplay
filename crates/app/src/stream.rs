//! A network stream in live mode (SPEC 5.5): the reconnect after a dropout, the NO SIGNAL events
//! on the live clock, and the facts for the FILE tab and the fact strip.

use anyplay_player::srt::SrtStats;
use anyplay_stream::{Backoff, BitRate, Dropouts, LossWindow, Protocol, StreamSpec};
use anyplay_ui::labels;
use anyplay_ui::model::{
    EventData, EventKind, FactCell, FactId, FactTag, FactValue, FaultEvent, Field, Row,
    StreamStatus, StreamView,
};
use std::time::Instant;

/// What a stream player reads each frame. `bytes` counts from the open; `None` when the
/// player has no count (mpv gives a rate instead).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamStats {
    /// mpv's demuxer rate, bits per second, for RTSP and RTMP.
    pub bit_rate: Option<f64>,
    pub srt: Option<SrtStats>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Connecting,
    Playing,
    /// No player. The next try starts at `retry_at`.
    Lost {
        retry_at: Instant,
    },
}

/// One stream from OPEN STREAM to CLOSE, across its reconnects.
pub struct StreamCtx {
    spec: StreamSpec,
    phase: Phase,
    backoff: Backoff,
    dropouts: Dropouts,
    bit_rate: BitRate,
    loss: LossWindow,
    stats: StreamStats,
    /// The reason of the last end, for the log. Never holds the passphrase: libsrt and mpv
    /// never see it in a URL.
    pub last_reason: Option<String>,
}

impl StreamCtx {
    pub fn new(spec: StreamSpec) -> Self {
        Self {
            spec,
            phase: Phase::Connecting,
            backoff: Backoff::default(),
            dropouts: Dropouts::default(),
            bit_rate: BitRate::default(),
            loss: LossWindow::default(),
            stats: StreamStats::default(),
            last_reason: None,
        }
    }

    pub fn spec(&self) -> &StreamSpec {
        &self.spec
    }

    /// A new connection starts.
    pub fn connecting(&mut self) {
        self.phase = Phase::Connecting;
        self.stats = StreamStats::default();
        self.bit_rate = BitRate::default();
        self.loss = LossWindow::default();
    }

    /// The first frame of a connection, at `clock` (the live clock, seconds of day).
    pub fn playing(&mut self, clock: f64) {
        self.phase = Phase::Playing;
        self.backoff.reset();
        // libsrt counts from the connect, so the window starts from zero.
        self.loss.sample(clock, 0);
        if self.dropouts.current().is_some() {
            self.dropouts.back(clock);
        }
    }

    /// The connection ended or did not start. A stream that played gets a NO SIGNAL from
    /// `clock`; the next try waits for the backoff.
    pub fn lost(&mut self, clock: f64, now: Instant, reason: String) {
        if self.phase == Phase::Playing {
            self.dropouts.lost(clock);
        }
        self.last_reason = Some(reason);
        self.phase = Phase::Lost {
            retry_at: now + self.backoff.next_wait(),
        };
    }

    /// True when the next try is due.
    pub fn retry_due(&self, now: Instant) -> bool {
        matches!(self.phase, Phase::Lost { retry_at } if now >= retry_at)
    }

    pub fn is_lost(&self) -> bool {
        matches!(self.phase, Phase::Lost { .. })
    }

    /// The player's numbers, read once a frame at `clock`.
    pub fn sample(&mut self, clock: f64, stats: StreamStats) {
        if let Some(s) = &stats.srt {
            let before = self.stats.srt.as_ref().map_or(0, |b| b.bytes);
            self.bit_rate.add(clock, s.bytes.saturating_sub(before));
            self.loss.sample(clock, s.lost);
        }
        self.stats = stats;
    }

    pub fn view(&self, now: Instant) -> StreamView {
        let status = match self.phase {
            Phase::Connecting if self.spec.is_listener() => StreamStatus::WaitingForSender,
            Phase::Connecting => StreamStatus::Connecting,
            Phase::Playing => StreamStatus::Playing,
            Phase::Lost { retry_at } => StreamStatus::NoSignal {
                next_try_s: retry_at.saturating_duration_since(now).as_secs_f64().ceil() as u64,
            },
        };
        StreamView {
            url: self.spec.display_url(),
            status,
        }
    }

    /// The NO SIGNAL events: one for each dropout, the last one open while the stream is down.
    pub fn events(&self) -> Vec<FaultEvent> {
        self.dropouts
            .ranges()
            .iter()
            .map(|&(start, end)| FaultEvent {
                kind: EventKind::StreamNoSignal,
                data: EventData::default(),
                start,
                end,
            })
            .collect()
    }

    fn bits_per_second(&self, clock: f64) -> Option<f64> {
        match self.spec.protocol {
            Protocol::Srt => self.bit_rate.bits_per_second(clock).map(|b| b as f64),
            _ => self.stats.bit_rate,
        }
    }

    /// PROTOCOL, REMOTE ADDRESS, BIT RATE, and for SRT ROUND TRIP, PACKET LOSS, RETRANSMITTED.
    pub fn rows(&self, clock: f64) -> Vec<Row> {
        let measured = |v: String| Field::Measured(v);
        let address = self
            .stats
            .srt
            .as_ref()
            .and_then(|s| s.peer.clone())
            .unwrap_or_else(|| self.spec.address());
        let mut rows = vec![
            Row::new(
                labels::PROTOCOL,
                Field::Header(protocol_label(self.spec.protocol).into()),
            ),
            Row::new(labels::REMOTE_ADDRESS, Field::Header(address)),
            Row::new(
                labels::BIT_RATE,
                self.bits_per_second(clock)
                    .map_or(Field::NotSet, |b| measured(crate::info::bit_rate_text(b))),
            ),
        ];
        if self.spec.protocol == Protocol::Srt {
            let s = self.stats.srt.clone().unwrap_or_default();
            rows.push(Row::new(
                labels::ROUND_TRIP,
                s.rtt_ms.map_or(Field::NotSet, |ms| {
                    measured(labels::with_unit(format!("{ms:.0}"), labels::MS))
                }),
            ));
            rows.push(Row::new(labels::PACKET_LOSS, measured(s.lost.to_string())));
            rows.push(Row::new(
                labels::RETRANSMITTED,
                measured(s.retransmitted.to_string()),
            ));
        }
        rows
    }

    /// The BIT RATE cell: the rate, and LOSS while SRT lost packets in the last ten seconds. The
    /// cell has no room for the protocol beside its caption; the URL and the FILE tab show it.
    pub fn fact_cell(&self, clock: f64) -> FactCell {
        let mut tags = Vec::new();
        if self.loss.recent_loss(clock) {
            tags.push(FactTag::new(labels::LOSS));
        }
        FactCell {
            id: FactId::BitRate,
            value: match self.bits_per_second(clock) {
                Some(b) => FactValue::Text(crate::info::bit_rate_text(b)),
                None => FactValue::NoHeader,
            },
            tags,
        }
    }
}

fn protocol_label(p: Protocol) -> &'static str {
    match p {
        Protocol::Srt => labels::SRT,
        Protocol::Rtsp => labels::RTSP,
        Protocol::Rtmp => labels::RTMP,
        Protocol::Rtmps => labels::RTMPS,
    }
}
