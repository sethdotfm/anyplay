//! The audio track facts of the AUDIO tab: title, language and flags, and the group rule for runs
//! of like mono tracks.

use crate::language::{Language, language};
use crate::model::Track;

/// A run of at least this many like mono tracks shows as one group.
pub const GROUP_MIN_TRACKS: usize = 4;
/// A group of at least this many tracks starts collapsed to its heading.
pub const GROUP_COLLAPSED_FROM: usize = 8;

impl Track {
    /// The `title` tag. MOV's `handler_name` ("SoundHandler") names the handler, not the track.
    pub fn title(&self) -> Option<&str> {
        self.tags
            .get("title")
            .map(str::trim)
            .filter(|t| !t.is_empty())
    }

    /// What the `language` tag says.
    pub fn language(&self) -> Language {
        language(self.tags.get("language"))
    }
}

/// One entry of the AUDIO tab, by position among the audio tracks (from 0). A group never
/// reorders tracks: its tracks are `first..=last`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioItem {
    Track(usize),
    Group { first: usize, last: usize },
}

/// Codec, sample rate, bit depth and language: what must match for two mono tracks to share a group.
type GroupKey<'a> = (Option<&'a str>, Option<u32>, Option<u32>, Language);

fn group_key(t: &Track) -> Option<GroupKey<'_>> {
    let a = t.audio()?;
    (a.channels == 1).then(|| {
        (
            t.codec_name.as_deref(),
            a.sample_rate,
            t.bit_depth,
            t.language(),
        )
    })
}

/// The AUDIO tab entries for `tracks` (the audio tracks in file order): runs of
/// `GROUP_MIN_TRACKS` or more adjacent mono tracks with the same codec, rate, depth and language
/// form a group, every other track is its own entry.
pub fn audio_items(tracks: &[&Track]) -> Vec<AudioItem> {
    let keys: Vec<_> = tracks.iter().map(|t| group_key(t)).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < tracks.len() {
        let mut end = i + 1;
        if keys[i].is_some() {
            while end < tracks.len() && keys[end] == keys[i] {
                end += 1;
            }
        }
        if end - i >= GROUP_MIN_TRACKS {
            out.push(AudioItem::Group {
                first: i,
                last: end - 1,
            });
        } else {
            out.extend((i..end).map(AudioItem::Track));
        }
        i = end;
    }
    out
}
