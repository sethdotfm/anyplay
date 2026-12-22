//! The active track (GLOSSARY): which audio track plays and is measured, the rule that picks it
//! at open, the track list that the tap and the loudness scan get, and the plan of a change.
//! The choice lasts for the session of one file and is never saved.

use anyplay_meters::graph::AudioTrack;
use anyplay_probe::{MediaInfo, Track};
use anyplay_ui::labels;
use anyplay_ui::model::{ActiveTrack, TrackChoice};

/// What the default rule reads of one audio track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackFacts {
    pub channels: u32,
    /// The `default` flag of the stream disposition.
    pub default: bool,
}

impl TrackFacts {
    pub fn of(media: &MediaInfo) -> Vec<TrackFacts> {
        media
            .audio_tracks()
            .map(|t| TrackFacts {
                channels: t.audio().map_or(0, |a| a.channels),
                default: t.flags().default,
            })
            .collect()
    }
}

/// The active track at open. Two or more tracks that are all mono are one set of channels (the
/// many-mono case), so ALL TRACKS; else the first track with the default flag, else the first.
pub fn default_track(tracks: &[TrackFacts]) -> Option<ActiveTrack> {
    if tracks.is_empty() {
        return None;
    }
    if tracks.len() >= 2 && tracks.iter().all(|t| t.channels == 1) {
        return Some(ActiveTrack::All);
    }
    let i = tracks.iter().position(|t| t.default).unwrap_or(0);
    Some(ActiveTrack::Track(i + 1))
}

/// The AUDIO TRACK list in its order: each track, then ALL TRACKS. One track or none has no list.
pub fn choices(count: usize) -> Vec<ActiveTrack> {
    if count < 2 {
        return Vec::new();
    }
    (1..=count)
        .map(ActiveTrack::Track)
        .chain([ActiveTrack::All])
        .collect()
}

/// Key T: the next entry of the list, and after ALL TRACKS the first track. `None` with fewer
/// than two tracks.
pub fn next(current: Option<ActiveTrack>, count: usize) -> Option<ActiveTrack> {
    let list = choices(count);
    let at = current.and_then(|c| list.iter().position(|p| *p == c));
    let i = at.map_or(0, |i| (i + 1) % list.len().max(1));
    list.get(i).copied()
}

/// The tracks that go into the graph: the active one, or all of them. The same list goes to
/// the tap (`[aidN]`) and to the loudness scan (`[0:a:N-1]`), so both measure one set.
pub fn tracks_for(all: &[AudioTrack], pick: Option<ActiveTrack>) -> Vec<AudioTrack> {
    match pick {
        Some(ActiveTrack::Track(n)) => all
            .iter()
            .filter(|t| t.aid as usize == n)
            .cloned()
            .collect(),
        _ => all.to_vec(),
    }
}

/// What the player does for a change of the active track.
#[derive(Clone, Debug, PartialEq)]
pub struct SwitchPlan {
    /// Stop the tap and start it again with these tracks. `None` when no tap runs.
    pub restart_tap: Option<Vec<AudioTrack>>,
    /// The value for mpv's `aid` when no tap runs (`lavfi-complex` picks the sound otherwise).
    pub aid: Option<String>,
    /// While paused the change seeks to the same time, so the new audio fills the pipeline.
    /// Position, pause state, speed and IN and OUT do not change.
    pub refill_seek: bool,
}

/// `["seek", "0", "relative+exact"]`: a seek to the current time.
pub const REFILL_SEEK: [&str; 3] = ["seek", "0", "relative+exact"];

pub fn plan_switch(
    tap_running: bool,
    all: &[AudioTrack],
    pick: ActiveTrack,
    paused: bool,
) -> SwitchPlan {
    if tap_running {
        SwitchPlan {
            restart_tap: Some(tracks_for(all, Some(pick))),
            aid: None,
            refill_seek: paused,
        }
    } else {
        SwitchPlan {
            restart_tap: None,
            aid: Some(aid_for(pick)),
            refill_seek: paused,
        }
    }
}

/// mpv's `aid` for a pick when no tap runs.
pub fn aid_for(pick: ActiveTrack) -> String {
    match pick {
        ActiveTrack::Track(n) => n.to_string(),
        // mpv plays one track at a time: without the merge graph it picks one itself.
        ActiveTrack::All => "auto".to_owned(),
    }
}

/// The track's name: its title, else the English language name, else nothing.
pub fn track_name(t: &Track) -> Option<String> {
    if let Some(title) = t.title() {
        return Some(title.to_uppercase());
    }
    match t.language() {
        anyplay_probe::Language::Named { name, .. } => Some(name.to_uppercase()),
        _ => None,
    }
}

/// The rows of the AUDIO TRACK list: `TRACK 2 | FRANCAIS | 2 CH`, then ALL TRACKS.
pub fn track_choices(media: &MediaInfo) -> Vec<TrackChoice> {
    let tracks: Vec<&Track> = media.audio_tracks().collect();
    choices(tracks.len())
        .into_iter()
        .map(|pick| TrackChoice {
            pick,
            text: match pick {
                ActiveTrack::Track(n) => {
                    let t = tracks[n - 1];
                    let channels = t.audio().map_or(0, |a| a.channels);
                    let head = labels::track_head(n, track_name(t).as_deref());
                    format!(
                        "{head}{}{}",
                        labels::SEPARATOR,
                        labels::channel_count(channels)
                    )
                }
                ActiveTrack::All => labels::ALL_TRACKS.to_owned(),
            },
        })
        .collect()
}

/// Why a change of the active track did not happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Live mode has one audio input.
    Live,
    /// A job keeps one answer for one track, so a change waits for its end.
    JobRunning,
    /// Not in the list: one track or none, or a track number the file does not have.
    NotAChoice,
}

/// The active track of the open file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActiveTracks {
    pick: Option<ActiveTrack>,
    count: usize,
}

impl ActiveTracks {
    /// The header probe gave the tracks: the default rule picks one.
    pub fn for_file(tracks: &[TrackFacts]) -> Self {
        Self {
            pick: default_track(tracks),
            count: tracks.len(),
        }
    }

    pub fn pick(&self) -> Option<ActiveTrack> {
        self.pick
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// Checks a change. `Ok(false)` when `pick` is active already.
    pub fn set(&mut self, pick: ActiveTrack, live: bool, job: bool) -> Result<bool, Refused> {
        if live {
            return Err(Refused::Live);
        }
        if !choices(self.count).contains(&pick) {
            return Err(Refused::NotAChoice);
        }
        if job {
            return Err(Refused::JobRunning);
        }
        if self.pick == Some(pick) {
            return Ok(false);
        }
        self.pick = Some(pick);
        Ok(true)
    }

    /// Key T.
    pub fn next(&self) -> Option<ActiveTrack> {
        next(self.pick, self.count)
    }
}
