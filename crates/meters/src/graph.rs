//! Filter strings for the audio tap (ADR 0004, spike results in `spike/RESULTS.md`).
//!
//! `lavfi_complex` merges all audio tracks and sends measurements to UDP from `anullsink` branches,
//! so the audible path has no measuring filter in it. The `af` string holds the monitor mix and
//! changes at run time without touching the measuring stages. Channels are
//! numbered from 1 across all tracks, as in SPEC section 6.1. Filter index `cN` is channel N+1.

use crate::parse::{END_KEY, FILL_KEY, LoudnessSource, MAX_CHANNELS};
use std::collections::BTreeSet;
use std::fmt;

/// One audio track of the file, in mpv's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioTrack {
    /// mpv's audio track id, from 1.
    pub aid: u32,
    pub channels: u32,
    /// The file names a stereo or surround layout. Mono tracks and tracks with unnamed channels
    /// are not measured for loudness on their own (SPEC section 6.2).
    pub standard_layout: bool,
}

impl AudioTrack {
    /// True for a track that gets its own loudness stage.
    pub fn has_loudness_source(&self) -> bool {
        self.channels >= 2 && self.standard_layout
    }
}

/// Where `ametadata` sends its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TapTarget {
    /// UDP on 127.0.0.1. The reader binds the port first, so the graph is built after binding.
    Udp(u16),
    /// A file or pipe path. Block buffering makes it too slow for meters, so this is only the
    /// fallback that ADR 0004 names.
    Path(String),
}

impl TapTarget {
    fn url(&self) -> String {
        match self {
            TapTarget::Udp(port) => format!("udp://127.0.0.1:{port}"),
            TapTarget::Path(p) => p.clone(),
        }
    }

    /// The `file=` value in the form that mpv gives to the filter graph parser.
    pub fn escaped(&self) -> String {
        escape_graph(&escape_option(&self.url()))
    }
}

/// Escapes a value for the filter's option list: the level that splits on `:`.
fn escape_option(s: &str) -> String {
    escape_chars(s, &['\\', '\'', ':', ' '])
}

/// Escapes for the filtergraph description. Colons are not special at this level, so the result
/// for `udp://h:1` is `udp\\://h\\:1`, the text that the spike proved.
fn escape_graph(s: &str) -> String {
    escape_chars(s, &['\\', '\'', '[', ']', ',', ';'])
}

fn escape_chars(s: &str, special: &[char]) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        if special.contains(&c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The targets for one graph. One `ebur128` stage cannot tell its records apart on a shared
/// socket, so each stage has its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TapTargets {
    pub levels: TapTarget,
    /// One for each audio track, by position. Only tracks with a loudness stage use theirs.
    pub tracks: Vec<TapTarget>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GraphError {
    NoAudio,
    EmptyTrack { aid: u32 },
    MissingTarget { track: usize },
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GraphError::NoAudio => write!(f, "no audio track"),
            GraphError::EmptyTrack { aid } => write!(f, "audio track {aid} has no channels"),
            GraphError::MissingTarget { track } => write!(f, "no tap target for track {track}"),
        }
    }
}

impl std::error::Error for GraphError {}

/// A track that has its own loudness stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackSource {
    /// Position in the track list.
    pub track: usize,
    /// First channel of the track, from 1.
    pub first_channel: u32,
    pub channels: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TapGraph {
    /// The value of the `lavfi-complex` option.
    pub lavfi_complex: String,
    /// Channels in the merged stream.
    pub channels: u32,
    /// Channels past the limit that the meters do not show.
    pub channels_not_shown: u32,
    /// Tracks with a loudness stage, in the order of their targets.
    pub sources: Vec<TrackSource>,
}

pub(crate) const ASTATS: &str = "astats=metadata=1:reset=1:measure_perchannel=Peak_level+RMS_level+Flat_factor+Peak_count:measure_overall=none";
pub(crate) const EBUR128: &str = "ebur128=metadata=1:peak=true";

/// The loudness stage of the tap. `ebur128` gives only the highest true peak since it started, so
/// levels at 192 kHz (what its own true peak uses) give the true peak of each record.
const EBUR128_TAP: &str = "ebur128=metadata=1,aresample=192000,astats=metadata=1:reset=1:measure_perchannel=Peak_level:measure_overall=none";

/// FFmpeg sends a datagram only when this many bytes have come.
const DATAGRAM: usize = 1472;

/// `ametadata` does not flush, so without more text the last records of a file stay in its buffer.
/// Over UDP each record ends with a mark and then text that pushes the record out.
pub(crate) fn ametadata(target: &TapTarget) -> String {
    let print = format!("ametadata=mode=print:file={}", target.escaped());
    match target {
        TapTarget::Udp(_) => format!(
            "ametadata=mode=add:key={END_KEY}:value=1,ametadata=mode=add:key={FILL_KEY}:value={},{print}",
            "0".repeat(DATAGRAM)
        ),
        TapTarget::Path(_) => print,
    }
}

/// A measuring stage that ends in `anullsink`. It sits on a branch, so the audible path has no
/// `ebur128` re-blocking and the audio that mpv plays passes through unchanged.
pub(crate) fn measure(filter: &str, target: &TapTarget) -> String {
    format!("{filter},{},anullsink", ametadata(target))
}

/// Builds the `lavfi-complex` string. Channels past 32 are left out. A track that crosses the limit
/// is cut to the channels that fit, and loses its own loudness stage.
pub fn build_lavfi_complex(
    tracks: &[AudioTrack],
    targets: &TapTargets,
) -> Result<TapGraph, GraphError> {
    let mut graph = build_graph(tracks, targets, &GraphShape::mpv())?;
    graph.lavfi_complex = graph.lavfi_complex.replace(EBUR128, EBUR128_TAP);
    Ok(graph)
}

/// What differs between the mpv tap and the loudness scan in ffmpeg.
pub(crate) struct GraphShape<'a> {
    /// Input pad of a track.
    pub pad: fn(&AudioTrack) -> String,
    /// The levels branch, up to the measuring filter and its target.
    pub levels: &'a dyn Fn(&TapTarget) -> String,
    /// A third branch of the merged stream, for the loudness of the routes.
    pub pair_branch: Option<String>,
    /// Filters that make each track start at 0 s and end with the file. `amerge` pairs samples,
    /// not times, and stops at the shortest input.
    pub align: Option<String>,
}

impl GraphShape<'_> {
    fn mpv() -> Self {
        GraphShape {
            pad: |t| format!("[aid{}]", t.aid),
            levels: &|target| measure(ASTATS, target),
            pair_branch: None,
            align: None,
        }
    }
}

pub(crate) fn build_graph(
    tracks: &[AudioTrack],
    targets: &TapTargets,
    shape: &GraphShape,
) -> Result<TapGraph, GraphError> {
    if tracks.is_empty() {
        return Err(GraphError::NoAudio);
    }
    if let Some(t) = tracks.iter().find(|t| t.channels == 0) {
        return Err(GraphError::EmptyTrack { aid: t.aid });
    }

    let mut stages = String::new();
    let mut labels = Vec::new();
    let mut sources = Vec::new();
    let mut used = 0u32;
    let total: u32 = tracks.iter().map(|t| t.channels).sum();

    for (i, t) in tracks.iter().enumerate() {
        let room = MAX_CHANNELS as u32 - used;
        if room == 0 {
            break;
        }
        let keep = t.channels.min(room);
        let aid = t.aid;
        if keep < t.channels {
            // The layout is a channel mask: FFmpeg has no default layout for most counts, and mpv
            // refuses an unnamed one.
            let map: Vec<String> = (0..keep).map(|c| format!("c{c}=c{c}")).collect();
            stages.push_str(&format!(
                "{}pan={:#x}|{}[t{aid}];",
                (shape.pad)(t),
                (1u64 << keep) - 1,
                map.join("|")
            ));
            labels.push(format!("[t{aid}]"));
        } else if t.has_loudness_source() {
            let target = targets
                .tracks
                .get(i)
                .ok_or(GraphError::MissingTarget { track: i })?;
            stages.push_str(&format!(
                "{}asplit[a{aid}][b{aid}];[b{aid}]{};",
                (shape.pad)(t),
                measure(EBUR128, target)
            ));
            labels.push(format!("[a{aid}]"));
            sources.push(TrackSource {
                track: i,
                first_channel: used + 1,
                channels: keep,
            });
        } else if t.channels == 1 && tracks.len() > 1 {
            // amerge sorts the channels by speaker when no two inputs name the same one, for
            // example mono tracks tagged C, L and R. The same name on each keeps the track order.
            stages.push_str(&format!("{}pan=FL|c0=c0[m{aid}];", (shape.pad)(t)));
            labels.push(format!("[m{aid}]"));
        } else {
            labels.push((shape.pad)(t));
        }
        if let (Some(align), Some(label), true) =
            (&shape.align, labels.last_mut(), tracks.len() > 1)
        {
            // amerge needs a fixed layout after aresample. channelmap copies the channels, where
            // pan remixes a named layout such as 4.0.
            let map: Vec<String> = (0..keep).map(|c| c.to_string()).collect();
            stages.push_str(&format!(
                "{label}{align},channelmap=map={}:channel_layout={:#x}[e{aid}];",
                map.join("|"),
                (1u64 << keep) - 1
            ));
            *label = format!("[e{aid}]");
        }
        used += keep;
    }

    let mut g = stages;
    if labels.len() > 1 {
        g.push_str(&labels.concat());
        g.push_str(&format!("amerge=inputs={},", labels.len()));
        if shape.align.is_some() {
            // amerge takes its times from the first input, which has none when it is all padding.
            g.push_str("asetpts=N/SR/TB,");
        }
    } else {
        g.push_str(&labels[0]);
    }
    match &shape.pair_branch {
        Some(pair) => {
            g.push_str("asplit=3[ao][t][p];[p]");
            g.push_str(pair);
            g.push_str(";[t]");
        }
        None => g.push_str("asplit[ao][t];[t]"),
    }
    g.push_str(&(shape.levels)(&targets.levels));

    Ok(TapGraph {
        lavfi_complex: g,
        channels: used,
        channels_not_shown: total - used,
        sources,
    })
}

/// Where one channel goes in the monitor mix: the tag under its meter (SPEC 6.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Route {
    Left,
    Right,
    /// Both outputs at equal gain.
    Mono,
    #[default]
    Off,
}

impl Route {
    /// The tag's cycle: L, R, M, X, L.
    pub fn next(self) -> Self {
        match self {
            Route::Left => Route::Right,
            Route::Right => Route::Mono,
            Route::Mono => Route::Off,
            Route::Off => Route::Left,
        }
    }

    fn to_left(self) -> bool {
        matches!(self, Route::Left | Route::Mono)
    }

    fn to_right(self) -> bool {
        matches!(self, Route::Right | Route::Mono)
    }
}

/// The monitor mix: which channels the operator hears. Channels count from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    /// The route of channel N is at index N-1. A channel past the end is off.
    pub routes: Vec<Route>,
    pub solo: BTreeSet<u32>,
    pub mute: BTreeSet<u32>,
}

impl Monitor {
    /// Channel 1 left and channel 2 right, or channel 1 on both outputs for a mono file.
    pub fn default_for(channels: u32) -> Self {
        if channels == 1 {
            return Self::with_pair(1, 1, 1);
        }
        Self::with_pair(1, 2, channels)
    }

    /// `left` on L and `right` on R, every other channel off. One channel for both is M.
    pub fn with_pair(left: u32, right: u32, channels: u32) -> Self {
        let routes = (1..=channels)
            .map(|c| match c {
                _ if c == left && c == right => Route::Mono,
                _ if c == left => Route::Left,
                _ if c == right => Route::Right,
                _ => Route::Off,
            })
            .collect();
        Monitor {
            routes,
            solo: BTreeSet::new(),
            mute: BTreeSet::new(),
        }
    }

    pub fn route(&self, channel: u32) -> Route {
        (channel as usize)
            .checked_sub(1)
            .and_then(|i| self.routes.get(i).copied())
            .unwrap_or_default()
    }

    /// Moves the channel's tag one step. False for a channel that is not in the mix.
    pub fn cycle(&mut self, channel: u32) -> bool {
        match (channel as usize)
            .checked_sub(1)
            .and_then(|i| self.routes.get_mut(i))
        {
            Some(r) => {
                *r = r.next();
                true
            }
            None => false,
        }
    }

    fn routed(&self, to: fn(Route) -> bool) -> Vec<u32> {
        (1..=self.routes.len() as u32)
            .filter(|&c| to(self.route(c)))
            .collect()
    }

    /// The routes as a plain pair: one channel on L and one on R, or one channel on M. `None` for
    /// any other mix, which the loudness caption calls the monitor mix.
    pub fn pair(&self) -> Option<(u32, u32)> {
        match (
            self.routed(Route::to_left).as_slice(),
            self.routed(Route::to_right).as_slice(),
        ) {
            (&[l], &[r]) => Some((l, r)),
            _ => None,
        }
    }
}

/// Gain for `n` equal channels that sum to at most 1, rounded down so that rounding cannot clip.
fn equal_gain(n: u32) -> String {
    let g = 1_000_000 / n;
    let s = format!("0.{g:06}");
    s.trim_end_matches('0').to_string()
}

/// One output side: the sum of `channels` at equal gain, or silence when there are none.
fn side(channels: &[u32]) -> String {
    match channels {
        [] => "0*c0".to_string(),
        [c] => format!("c{}", c - 1),
        many => {
            let g = equal_gain(many.len() as u32);
            many.iter()
                .map(|c| format!("{g}*c{}", c - 1))
                .collect::<Vec<_>>()
                .join("+")
        }
    }
}

/// The `pan` filter for the monitor mix. `channels` is the merged channel count. A solo set
/// replaces the routes. A muted channel, or one that is not in the file, gives silence.
pub fn pan_filter(monitor: &Monitor, channels: u32) -> String {
    let audible = |c: &u32| (1..=channels).contains(c) && !monitor.mute.contains(c);
    if monitor.solo.is_empty() {
        let pick = |to: fn(Route) -> bool| -> Vec<u32> {
            (1..=channels)
                .filter(|&c| to(monitor.route(c)))
                .filter(audible)
                .collect()
        };
        format!(
            "pan=stereo|c0={}|c1={}",
            side(&pick(Route::to_left)),
            side(&pick(Route::to_right))
        )
    } else {
        let set: Vec<u32> = monitor.solo.iter().copied().filter(audible).collect();
        let mix = side(&set);
        format!("pan=stereo|c0={mix}|c1={mix}")
    }
}

/// The `af` value: the monitor mix, plus a loudness branch of the routes alone when `loudness`
/// has a target. The branch reads the routes from the merged stream, so solo and mute do not
/// change it and it matches the scan (SPEC section 6.2). It is a filter of its own, so mpv keeps it
/// running when only solo or mute changes. Pass it to mpv as an argument
/// (`mpv_command` with `af set`), not through the command-string parser, which treats
/// backslashes itself.
pub fn af_string(monitor: &Monitor, channels: u32, loudness: Option<&TapTarget>) -> String {
    let pan = pan_filter(monitor, channels);
    match loudness {
        Some(t) => {
            let routes_only = Monitor {
                routes: monitor.routes.clone(),
                solo: BTreeSet::new(),
                mute: BTreeSet::new(),
            };
            format!(
                "lavfi=[asplit[a][b];[b]{},{};[a]anull],lavfi=[{pan}]",
                pan_filter(&routes_only, channels),
                measure(EBUR128_TAP, t)
            )
        }
        None => format!("lavfi=[{pan}]"),
    }
}

/// Picks the loudness source for a monitor pair (SPEC section 6.2). Both channels in one track
/// with a stereo or surround layout select that track. Everything else selects the pair.
pub fn loudness_source(pair: (u32, u32), tracks: &[AudioTrack]) -> LoudnessSource {
    let find = |ch: u32| {
        let mut first = 1;
        for (i, t) in tracks.iter().enumerate() {
            if ch >= first && ch < first + t.channels {
                return Some(i);
            }
            first += t.channels;
        }
        None
    };
    match (find(pair.0), find(pair.1)) {
        (Some(a), Some(b))
            if a == b && tracks[a].has_loudness_source() && a <= u8::MAX as usize =>
        {
            LoudnessSource::Track(a as u8)
        }
        _ => LoudnessSource::Pair,
    }
}

/// The loudness source for the routes: a track for a plain pair inside one, else the monitor
/// mix, which `LoudnessSource::Pair` names.
pub fn monitor_source(monitor: &Monitor, tracks: &[AudioTrack]) -> LoudnessSource {
    monitor
        .pair()
        .map_or(LoudnessSource::Pair, |p| loudness_source(p, tracks))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mono(aid: u32) -> AudioTrack {
        AudioTrack {
            aid,
            channels: 1,
            standard_layout: false,
        }
    }
    fn stereo(aid: u32) -> AudioTrack {
        AudioTrack {
            aid,
            channels: 2,
            standard_layout: true,
        }
    }
    fn surround(aid: u32) -> AudioTrack {
        AudioTrack {
            aid,
            channels: 6,
            standard_layout: true,
        }
    }
    fn targets(n: usize) -> TapTargets {
        TapTargets {
            levels: TapTarget::Udp(9000),
            tracks: (0..n).map(|i| TapTarget::Udp(9100 + i as u16)).collect(),
        }
    }
    fn set(v: &[u32]) -> BTreeSet<u32> {
        v.iter().copied().collect()
    }
    /// Routes for 32 channels, so a pair can name a channel that the file does not have.
    fn monitor(pair: (u32, u32), solo: &[u32], mute: &[u32]) -> Monitor {
        Monitor {
            solo: set(solo),
            mute: set(mute),
            ..Monitor::with_pair(pair.0, pair.1, 32)
        }
    }
    fn routes(r: &[Route]) -> Monitor {
        Monitor {
            routes: r.to_vec(),
            solo: BTreeSet::new(),
            mute: BTreeSet::new(),
        }
    }
    /// One output side: (channel number, gain) for each term.
    type Side = Vec<(u32, f64)>;

    fn terms(side: &str) -> Side {
        if side == "0*c0" {
            return Vec::new();
        }
        side.split('+')
            .map(|t| match t.split_once('*') {
                Some((g, c)) => (c[1..].parse::<u32>().unwrap() + 1, g.parse().unwrap()),
                None => (t[1..].parse::<u32>().unwrap() + 1, 1.0),
            })
            .collect()
    }
    fn sides(pan: &str) -> (Side, Side) {
        let mut it = pan.trim_start_matches("pan=stereo|").split('|');
        let l = it.next().unwrap().trim_start_matches("c0=");
        let r = it.next().unwrap().trim_start_matches("c1=");
        (terms(l), terms(r))
    }

    #[test]
    fn route_tag_cycles_l_r_m_x() {
        use Route::*;
        assert_eq!(Left.next(), Right);
        assert_eq!(Right.next(), Mono);
        assert_eq!(Mono.next(), Off);
        assert_eq!(Off.next(), Left);
        let mut m = Monitor::default_for(4);
        let mut seen = vec![m.route(3)];
        for _ in 0..4 {
            assert!(m.cycle(3));
            seen.push(m.route(3));
        }
        assert_eq!(seen, [Off, Left, Right, Mono, Off]);
        // Only the pressed channel moves.
        assert_eq!(m.routes, [Left, Right, Off, Off]);
        // A channel that is not in the mix does nothing.
        assert!(!m.cycle(0));
        assert!(!m.cycle(5));
        assert_eq!(m.routes, [Left, Right, Off, Off]);
        assert_eq!(m.route(0), Off);
        assert_eq!(m.route(9), Off);
    }

    #[test]
    fn default_routes_stereo_and_mono() {
        use Route::*;
        assert_eq!(Monitor::default_for(2).routes, [Left, Right]);
        assert_eq!(
            Monitor::default_for(6).routes,
            [Left, Right, Off, Off, Off, Off]
        );
        assert_eq!(Monitor::default_for(1).routes, [Mono]);
        assert!(Monitor::default_for(0).routes.is_empty());
        let d = Monitor::default_for(16);
        assert!(d.solo.is_empty() && d.mute.is_empty());
        assert_eq!(d.pair(), Some((1, 2)));
        assert_eq!(Monitor::default_for(1).pair(), Some((1, 1)));
    }

    #[test]
    fn pan_string_for_routes() {
        use Route::*;
        // L, R, M and X: M goes to both sides, X to neither.
        let p = pan_filter(&routes(&[Left, Right, Mono, Off]), 4);
        assert_eq!(p, "pan=stereo|c0=0.5*c0+0.5*c2|c1=0.5*c1+0.5*c2");
        // Several channels on one side share it at equal gain, which sums to at most 1.
        for n in 1..=32u32 {
            let m = routes(&vec![Left; n as usize]);
            let (l, r) = sides(&pan_filter(&m, 32));
            assert_eq!(l.len(), n as usize);
            let sum: f64 = l.iter().map(|t| t.1).sum();
            assert!(sum <= 1.0 + 1e-9 && sum > 0.99, "n={n} sum={sum}");
            assert!(r.is_empty(), "the right side is silent");
        }
        let (l, r) = sides(&pan_filter(&routes(&[Left, Left, Right, Mono, Mono]), 5));
        assert_eq!(l, [(1, 0.25), (2, 0.25), (4, 0.25), (5, 0.25)]);
        assert_eq!(r, [(3, 0.333333), (4, 0.333333), (5, 0.333333)]);
        // A side with no channel is silent, and so is a mix with every channel off.
        assert_eq!(
            pan_filter(&routes(&[Off, Right]), 2),
            "pan=stereo|c0=0*c0|c1=c1"
        );
        assert_eq!(
            pan_filter(&routes(&[Off, Off]), 2),
            "pan=stereo|c0=0*c0|c1=0*c0"
        );
        // One M channel alone is the same on both sides.
        assert_eq!(
            pan_filter(&routes(&[Off, Off, Mono]), 3),
            "pan=stereo|c0=c2|c1=c2"
        );
        // A route past the file's channels is silent.
        assert_eq!(
            pan_filter(&routes(&[Left, Off, Off, Right]), 2),
            "pan=stereo|c0=c0|c1=0*c0"
        );
        // Mute takes a channel out of its sides, and the rest share the side.
        let mut m = routes(&[Left, Left, Mono]);
        m.mute.insert(2);
        assert_eq!(pan_filter(&m, 3), "pan=stereo|c0=0.5*c0+0.5*c2|c1=c2");
        // Solo replaces the routes and plays on both sides.
        m.solo.insert(1);
        assert_eq!(pan_filter(&m, 3), "pan=stereo|c0=c0|c1=c0");
    }

    #[test]
    fn monitor_press_cycles_l_r_m_x_for_any_channel() {
        use Route::*;
        // Every channel of a 6 channel file takes the same four steps, whatever the others do.
        for n in 1..=6u32 {
            let mut m = Monitor::default_for(6);
            let start = m.route(n);
            let mut seen = vec![start];
            for _ in 0..4 {
                assert!(m.cycle(n));
                seen.push(m.route(n));
            }
            assert_eq!(
                seen.last(),
                Some(&start),
                "four presses return, channel {n}"
            );
            let mut steps = seen[..4].to_vec();
            steps.sort_by_key(|r| *r as u8);
            let mut all = [Left, Right, Mono, Off];
            all.sort_by_key(|r| *r as u8);
            assert_eq!(steps, all, "channel {n} visits L, R, M and X");
            for other in (1..=6).filter(|&c| c != n) {
                assert_eq!(m.route(other), Monitor::default_for(6).route(other));
            }
        }
        // The order from L is L, R, M, X.
        let mut m = routes(&[Left]);
        let order: Vec<_> = (0..4)
            .map(|_| {
                m.cycle(1);
                m.route(1)
            })
            .collect();
        assert_eq!(order, [Right, Mono, Off, Left]);
    }

    #[test]
    fn several_channels_share_one_side() {
        use Route::*;
        let (l, r) = sides(&pan_filter(&routes(&[Left, Left, Right]), 3));
        assert_eq!(l, [(1, 0.5), (2, 0.5)]);
        assert_eq!(r, [(3, 1.0)]);
        let (l, r) = sides(&pan_filter(&routes(&[Right, Right, Right, Left]), 4));
        assert_eq!(l, [(4, 1.0)]);
        assert_eq!(r, [(1, 0.333333), (2, 0.333333), (3, 0.333333)]);
    }

    #[test]
    fn mono_sums_to_both_sides() {
        use Route::*;
        // Two M channels share both sides at equal gain.
        assert_eq!(
            pan_filter(&routes(&[Mono, Mono]), 2),
            "pan=stereo|c0=0.5*c0+0.5*c1|c1=0.5*c0+0.5*c1"
        );
        // M joins the channels that already share a side.
        let (l, r) = sides(&pan_filter(&routes(&[Left, Right, Mono]), 3));
        assert_eq!(l, [(1, 0.5), (3, 0.5)]);
        assert_eq!(r, [(2, 0.5), (3, 0.5)]);
        // A lone M channel is full level on both sides.
        assert_eq!(pan_filter(&routes(&[Mono]), 1), "pan=stereo|c0=c0|c1=c0");
    }

    #[test]
    fn routes_name_a_pair_only_when_plain() {
        use Route::*;
        assert_eq!(routes(&[Off, Right, Left]).pair(), Some((3, 2)));
        assert_eq!(routes(&[Off, Mono]).pair(), Some((2, 2)));
        assert_eq!(routes(&[Left, Left, Right]).pair(), None);
        assert_eq!(routes(&[Left, Mono]).pair(), None);
        assert_eq!(routes(&[Left]).pair(), None);
        assert_eq!(routes(&[Off, Off]).pair(), None);
        let tracks = [stereo(1), mono(2), mono(3)];
        assert_eq!(
            monitor_source(&routes(&[Left, Right]), &tracks),
            LoudnessSource::Track(0)
        );
        assert_eq!(
            monitor_source(&routes(&[Off, Off, Left, Right]), &tracks),
            LoudnessSource::Pair
        );
        assert_eq!(
            monitor_source(&routes(&[Left, Right, Mono]), &tracks),
            LoudnessSource::Pair
        );
    }

    #[test]
    fn graph_16_mono() {
        let tracks: Vec<_> = (1..=16).map(mono).collect();
        let g = build_lavfi_complex(&tracks, &targets(16)).unwrap();
        // The spike's astats options, now on an anullsink branch.
        let ins: String = (1..=16)
            .map(|n| format!("[aid{n}]pan=FL|c0=c0[m{n}];"))
            .chain((1..=16).map(|n| format!("[m{n}]")))
            .collect();
        let want = format!(
            "{ins}amerge=inputs=16,asplit[ao][t];[t]astats=metadata=1:reset=1:measure_perchannel=Peak_level+RMS_level+Flat_factor+Peak_count:measure_overall=none,{},anullsink",
            ametadata(&TapTarget::Udp(9000))
        );
        assert_eq!(g.lavfi_complex, want);
        assert_eq!(g.channels, 16);
        assert_eq!(g.channels_not_shown, 0);
        assert!(g.sources.is_empty());
        assert!(!g.lavfi_complex.contains("ebur128"));
    }

    #[test]
    fn graph_mixed_layouts() {
        let tracks = [stereo(1), surround(2), mono(3), mono(4)];
        let g = build_lavfi_complex(&tracks, &targets(4)).unwrap();
        let s = &g.lavfi_complex;
        let out = |port| ametadata(&TapTarget::Udp(port));
        assert!(s.starts_with(&format!(
            "[aid1]asplit[a1][b1];[b1]ebur128=metadata=1,aresample=192000,astats=metadata=1:reset=1:measure_perchannel=Peak_level:measure_overall=none,{},anullsink;\
             [aid2]asplit[a2][b2];[b2]ebur128=metadata=1,aresample=192000,astats=metadata=1:reset=1:measure_perchannel=Peak_level:measure_overall=none,{},anullsink;",
            out(9100),
            out(9101)
        )), "{s}");
        assert!(
            s.contains("[aid3]pan=FL|c0=c0[m3];[aid4]pan=FL|c0=c0[m4];[a1][a2][m3][m4]amerge=inputs=4,asplit[ao][t];[t]astats="),
            "{s}"
        );
        assert_eq!(s.matches("ebur128").count(), 2);
        assert_eq!(g.channels, 10);
        assert_eq!(
            g.sources,
            vec![
                TrackSource {
                    track: 0,
                    first_channel: 1,
                    channels: 2
                },
                TrackSource {
                    track: 1,
                    first_channel: 3,
                    channels: 6
                },
            ]
        );
        // Every ebur128 stage ends in anullsink, so none of them is in the audible path.
        assert_eq!(s.matches("anullsink").count(), 3);
        // A multichannel track without a named layout is not measured on its own.
        let odd = AudioTrack {
            aid: 1,
            channels: 4,
            standard_layout: false,
        };
        let g = build_lavfi_complex(&[odd, mono(2)], &targets(2)).unwrap();
        assert!(!g.lavfi_complex.contains("ebur128"));
    }

    #[test]
    fn graph_one_track() {
        let g = build_lavfi_complex(&[mono(1)], &targets(1)).unwrap();
        assert!(!g.lavfi_complex.contains("amerge"));
        assert!(
            g.lavfi_complex
                .starts_with("[aid1]asplit[ao][t];[t]astats=")
        );
        assert!(g.lavfi_complex.ends_with(",anullsink"));
        // One 5.1 track keeps its loudness branch.
        let g = build_lavfi_complex(&[surround(1)], &targets(1)).unwrap();
        assert!(!g.lavfi_complex.contains("amerge"));
        assert!(
            g.lavfi_complex
                .starts_with("[aid1]asplit[a1][b1];[b1]ebur128=metadata=1,aresample=192000,astats=metadata=1:reset=1:measure_perchannel=Peak_level:measure_overall=none,ametadata=")
        );
        assert!(g.lavfi_complex.contains("[a1]asplit[ao][t];[t]astats="));
        assert_eq!(g.channels, 6);
        assert_eq!(g.sources.len(), 1);
    }

    #[test]
    fn graph_caps_at_32() {
        let tracks: Vec<_> = (1..=40).map(mono).collect();
        let g = build_lavfi_complex(&tracks, &targets(40)).unwrap();
        assert_eq!(g.channels, 32);
        assert_eq!(g.channels_not_shown, 8);
        assert!(g.lavfi_complex.contains("amerge=inputs=32"));
        assert!(g.lavfi_complex.contains("[aid32]"));
        assert!(!g.lavfi_complex.contains("[aid33]"));

        // 5.1 tracks: the sixth would end at channel 36, so it is cut to 2 channels.
        let tracks: Vec<_> = (1..=6).map(surround).collect();
        let g = build_lavfi_complex(&tracks, &targets(6)).unwrap();
        assert_eq!(g.channels, 32);
        assert_eq!(g.channels_not_shown, 4);
        assert!(g.lavfi_complex.contains("[aid6]pan=0x3|c0=c0|c1=c1[t6];"));
        assert_eq!(g.sources.len(), 5);

        // Exactly 32 leaves nothing out.
        let tracks: Vec<_> = (1..=32).map(mono).collect();
        assert_eq!(
            build_lavfi_complex(&tracks, &targets(32))
                .unwrap()
                .channels_not_shown,
            0
        );

        // A cut track at the end of a list that leaves one input needs no merge stage name.
        let g = build_lavfi_complex(&[mono(1), surround(2)], &targets(2)).unwrap();
        assert_eq!(g.channels, 7);
    }

    #[test]
    fn graph_errors() {
        assert_eq!(
            build_lavfi_complex(&[], &targets(0)),
            Err(GraphError::NoAudio)
        );
        let empty = AudioTrack {
            aid: 3,
            channels: 0,
            standard_layout: false,
        };
        assert_eq!(
            build_lavfi_complex(&[mono(1), empty], &targets(2)),
            Err(GraphError::EmptyTrack { aid: 3 })
        );
        assert_eq!(
            build_lavfi_complex(&[stereo(1)], &targets(0)),
            Err(GraphError::MissingTarget { track: 0 })
        );
        // A mono track needs no target.
        assert!(build_lavfi_complex(&[mono(1)], &targets(0)).is_ok());
    }

    #[test]
    fn pan_monitor_pair() {
        assert_eq!(
            pan_filter(&monitor((3, 4), &[], &[]), 16),
            "pan=stereo|c0=c2|c1=c3"
        );
        assert_eq!(
            pan_filter(&Monitor::default_for(16), 16),
            "pan=stereo|c0=c0|c1=c1"
        );
        assert_eq!(
            pan_filter(&Monitor::default_for(1), 1),
            "pan=stereo|c0=c0|c1=c0"
        );
        // The same channel on both sides is fine.
        assert_eq!(
            pan_filter(&monitor((5, 5), &[], &[]), 16),
            "pan=stereo|c0=c4|c1=c4"
        );
        // A channel that the file does not have is silent.
        assert_eq!(
            pan_filter(&monitor((1, 9), &[], &[]), 4),
            "pan=stereo|c0=c0|c1=0*c0"
        );
    }

    #[test]
    fn pan_solo_set() {
        let p = pan_filter(&monitor((1, 2), &[5, 9], &[]), 16);
        assert_eq!(p, "pan=stereo|c0=0.5*c4+0.5*c8|c1=0.5*c4+0.5*c8");
        assert_eq!(
            pan_filter(&monitor((1, 2), &[5], &[]), 16),
            "pan=stereo|c0=c4|c1=c4"
        );
        // The gains add up to at most 1 for every set size, so the mix cannot clip.
        for n in 1..=32u32 {
            let solo: Vec<u32> = (1..=n).collect();
            let p = pan_filter(&monitor((1, 2), &solo, &[]), 32);
            let c0 = p.split('|').nth(1).unwrap().trim_start_matches("c0=");
            let sum: f64 = if n == 1 {
                1.0
            } else {
                c0.split('+')
                    .map(|t| t.split('*').next().unwrap().parse::<f64>().unwrap())
                    .sum()
            };
            assert!(sum <= 1.0 + 1e-9 && sum > 0.99, "n={n} sum={sum}");
        }
        assert_eq!(equal_gain(3), "0.333333");
        assert_eq!(equal_gain(6), "0.166666");
    }

    #[test]
    fn pan_mute() {
        assert_eq!(
            pan_filter(&monitor((3, 4), &[], &[3]), 16),
            "pan=stereo|c0=0*c0|c1=c3"
        );
        assert_eq!(
            pan_filter(&monitor((3, 4), &[], &[3, 4]), 16),
            "pan=stereo|c0=0*c0|c1=0*c0"
        );
        // Mute also removes a soloed channel, and the rest share the level.
        assert_eq!(
            pan_filter(&monitor((1, 2), &[5, 9, 12], &[9]), 16),
            "pan=stereo|c0=0.5*c4+0.5*c11|c1=0.5*c4+0.5*c11"
        );
        assert_eq!(
            pan_filter(&monitor((1, 2), &[5], &[5]), 16),
            "pan=stereo|c0=0*c0|c1=0*c0"
        );
        // Mute of a channel outside the pair changes nothing.
        assert_eq!(
            pan_filter(&monitor((1, 2), &[], &[7]), 16),
            "pan=stereo|c0=c0|c1=c1"
        );
    }

    #[test]
    fn af_string_adds_pair_loudness() {
        let m = monitor((1, 2), &[], &[]);
        assert_eq!(af_string(&m, 16, None), "lavfi=[pan=stereo|c0=c0|c1=c1]");
        assert_eq!(
            af_string(&m, 16, Some(&TapTarget::Udp(9200))),
            format!(
                "lavfi=[asplit[a][b];[b]pan=stereo|c0=c0|c1=c1,ebur128=metadata=1,aresample=192000,astats=metadata=1:reset=1:measure_perchannel=Peak_level:measure_overall=none,{},anullsink;[a]anull],lavfi=[pan=stereo|c0=c0|c1=c1]",
                ametadata(&TapTarget::Udp(9200))
            )
        );
        // Solo and mute change what is heard, not what is measured.
        let m = monitor((3, 4), &[7], &[3]);
        let af = af_string(&m, 16, Some(&TapTarget::Udp(9200)));
        assert!(af.contains("[b]pan=stereo|c0=c2|c1=c3,ebur128"), "{af}");
        assert!(af.ends_with(",lavfi=[pan=stereo|c0=c6|c1=c6]"), "{af}");
    }

    #[test]
    fn loudness_source_rule() {
        let tracks = [stereo(1), surround(2), mono(3), mono(4)];
        // Channels: track 1 = 1-2, track 2 = 3-8, tracks 3 and 4 = 9 and 10.
        assert_eq!(loudness_source((1, 2), &tracks), LoudnessSource::Track(0));
        assert_eq!(loudness_source((3, 4), &tracks), LoudnessSource::Track(1));
        assert_eq!(loudness_source((7, 8), &tracks), LoudnessSource::Track(1));
        // A pair across two tracks, two mono tracks, or a pair with one mono channel.
        assert_eq!(loudness_source((2, 3), &tracks), LoudnessSource::Pair);
        assert_eq!(loudness_source((9, 10), &tracks), LoudnessSource::Pair);
        assert_eq!(loudness_source((8, 9), &tracks), LoudnessSource::Pair);
        // A track with no standard layout, and channels that do not exist.
        let odd = [AudioTrack {
            aid: 1,
            channels: 4,
            standard_layout: false,
        }];
        assert_eq!(loudness_source((1, 2), &odd), LoudnessSource::Pair);
        assert_eq!(loudness_source((1, 9), &tracks), LoudnessSource::Pair);
        assert_eq!(loudness_source((0, 1), &tracks), LoudnessSource::Pair);
        // One channel on both outputs inside a stereo track still selects the track.
        assert_eq!(loudness_source((2, 2), &tracks), LoudnessSource::Track(0));
    }

    #[test]
    fn a_datagram_record_ends_with_a_mark_and_a_file_record_does_not() {
        let udp = ametadata(&TapTarget::Udp(9123));
        let (end, fill) = (udp.find(END_KEY).unwrap(), udp.find(FILL_KEY).unwrap());
        assert!(end < fill && fill < udp.find("mode=print").unwrap());
        assert!(udp.ends_with("mode=print:file=udp\\\\://127.0.0.1\\\\:9123"));
        assert_eq!(
            ametadata(&TapTarget::Path("a.txt".into())),
            "ametadata=mode=print:file=a.txt"
        );
    }

    #[test]
    fn path_escaping() {
        // The UDP form is the text that the spike proved.
        assert_eq!(
            TapTarget::Udp(9123).escaped(),
            "udp\\\\://127.0.0.1\\\\:9123"
        );
        // A Windows pipe path: every backslash doubles at each of the two levels.
        assert_eq!(
            TapTarget::Path(r"\\.\pipe\anyplay".into()).escaped(),
            r"\\\\\\\\.\\\\pipe\\\\anyplay"
        );
        // Spaces and colons in a path.
        assert_eq!(
            TapTarget::Path("/tmp/my dir/a:b".into()).escaped(),
            "/tmp/my\\\\ dir/a\\\\:b"
        );
        // Characters that the graph syntax reserves.
        assert_eq!(
            TapTarget::Path("a,b;c[d]e'f".into()).escaped(),
            "a\\,b\\;c\\[d\\]e\\\\\\'f"
        );
    }
}
