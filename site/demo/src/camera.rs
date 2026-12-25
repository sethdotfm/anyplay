//! The made-up devices of the CAMERA panel, and the live input that one of them gives.

use crate::audio::Meters;
use anyplay_ui::model::{
    ColorTab, CueList, FactCell, FactId, FactStrip, FactTag, FactValue, Field, Loudness, Row, Tabs,
    Track, ViewModel,
};
use anyplay_ui::source::{
    self, AudioChoice, Color, Formats, InUse, Source, SourceKind, SourceMode, Sources,
};
use anyplay_ui::{clock, labels};

/// The meters read the synthetic sound from here on: it has no clip and no silence after the file.
const SOUND_FROM_S: f64 = 60.0;
/// The channels of each made-up audio input.
const CHANNELS: usize = 2;

const fn mode(width: u32, height: u32, fps: f64, color: Color) -> SourceMode {
    SourceMode {
        width,
        height,
        fps,
        color: Some(color),
    }
}

fn device(
    id: &str,
    kind: SourceKind,
    name: &str,
    modes: &[SourceMode],
    audio: &[&str],
    default_audio: Option<&str>,
) -> Source {
    Source {
        id: id.to_owned(),
        kind,
        name: name.to_owned(),
        formats: Formats::Modes(modes.to_vec()),
        audio: audio
            .iter()
            .map(|a| AudioChoice {
                id: (*a).to_owned(),
                name: (*a).to_owned(),
            })
            .collect(),
        last_mode: None,
        default_audio: default_audio.map(str::to_owned),
        busy: false,
        playable: true,
        missing_audio: None,
    }
}

/// Modes that depend on each other, so a new SIZE moves FRAME RATE and COLOR and shows WAS.
pub fn devices() -> Sources {
    let studio = [
        mode(3840, 2160, 29.97, Color::Nv12),
        mode(3840, 2160, 25.0, Color::Nv12),
        mode(1920, 1080, 59.94, Color::Uyvy),
        mode(1920, 1080, 50.0, Color::Uyvy),
        mode(1920, 1080, 29.97, Color::Uyvy),
        mode(1920, 1080, 29.97, Color::Nv12),
        mode(1920, 1080, 25.0, Color::Uyvy),
        mode(1280, 720, 59.94, Color::Uyvy),
    ];
    let desk = [
        mode(1280, 720, 30.0, Color::Nv12),
        mode(640, 480, 30.0, Color::Yuyv),
    ];
    let inputs = ["Studio Camera", "Line In"];
    let mut card = device(
        "card",
        SourceKind::Card,
        "SDI Card Input 1",
        &[mode(1920, 1080, 25.0, Color::Uyvy)],
        &[],
        None,
    );
    card.playable = false;
    let mut first = device(
        "studio",
        SourceKind::Camera,
        "Studio Camera",
        &studio,
        &inputs,
        Some(inputs[0]),
    );
    // As if the operator used it before, so that the panel starts on an HD size.
    first.last_mode = Some(studio[2]);
    let second = device(
        "desk",
        SourceKind::Camera,
        "Desk Camera",
        &desk,
        &inputs,
        None,
    );
    Sources {
        list: vec![first, second, card],
        ..Sources::default()
    }
}

/// Opens a device, and remembers its mode and audio input as the app does.
pub fn open(sources: &mut Sources, id: &str, mode: Option<SourceMode>, audio: Option<&str>) {
    let Some(s) = sources.list.iter_mut().find(|s| s.id == id && s.playable) else {
        return;
    };
    s.last_mode = mode;
    s.default_audio = audio.map(str::to_owned);
    sources.last = Some(id.to_owned());
    sources.in_use = Some(InUse {
        id: id.to_owned(),
        name: s.name.clone(),
        mode,
        audio: s
            .audio
            .iter()
            .find(|a| Some(a.id.as_str()) == audio)
            .cloned(),
        size: None,
        rate: None,
        running: true,
    });
}

/// Where the sound is, `seconds` after the open.
pub fn sound_position(seconds: f64) -> f64 {
    SOUND_FROM_S + seconds
}

/// Fills the view of a live input, as `live_view_model` in `crates/app/src/app.rs` does.
pub fn fill(vm: &mut ViewModel, in_use: &InUse, seconds: f64, meters: &Meters) {
    let mode_text = in_use.mode.map(|m| {
        let size = source::size_label((m.width, m.height));
        format!("{size} {}", source::rate_label(m.fps))
    });
    vm.top_bar.name.clone_from(&in_use.name);
    vm.top_bar.summary.clone_from(&mode_text);
    vm.transport = anyplay_ui::model::Transport {
        playing: true,
        speed: 1.0,
        position: seconds,
        timecode: clock::hms(seconds as u64),
        timecode_not_set: true,
        clock_time: true,
        ..Default::default()
    };
    if in_use.audio.is_some() {
        vm.audio = meters.audio();
        vm.audio.channels.truncate(CHANNELS);
        vm.audio.tracks = vec![Track {
            number: 1,
            channel_count: CHANNELS,
            layout: "stereo".into(),
        }];
        vm.loudness = Loudness {
            source: labels::ch_pair(1, 2),
            counted_from: Some(0.0),
            ..meters.loudness()
        };
    }
    let audio = in_use.audio.as_ref();
    let row = |name, value: &str| Row::new(name, Field::Header(value.to_owned()));
    let assumed = |name, value: &str| Row {
        name,
        value: Field::NotSet,
        assumed: Some(value.to_owned()),
    };
    vm.tabs = Tabs {
        color: ColorTab {
            rows: vec![
                assumed(labels::PRIMARIES, "BT.709"),
                assumed(labels::TRANSFER, "BT.1886"),
                assumed(labels::MATRIX, "BT.709"),
                assumed(labels::RANGE, "LIMITED"),
            ],
            ..ColorTab::default()
        },
        captions: CueList::Live,
        ..Tabs::default()
    };
    vm.tabs.file.rows = vec![
        row(labels::VIDEO_IN, &in_use.name),
        row(labels::MODE, mode_text.as_deref().unwrap_or_default()),
        row(
            labels::AUDIO_IN,
            audio.map_or(labels::NO_AUDIO, |a| a.name.as_str()),
        ),
    ];
    let cell = |id, value: String, tag: Option<&str>| FactCell {
        id,
        value: FactValue::Text(value),
        tags: tag.map(FactTag::new).into_iter().collect(),
    };
    vm.fact_strip = FactStrip::default();
    if let Some(m) = in_use.mode {
        vm.fact_strip.cells = vec![
            cell(
                FactId::FrameSize,
                format!("{}\u{d7}{}", m.width, m.height),
                None,
            ),
            cell(FactId::FrameRate, source::rate_label(m.fps), None),
            cell(
                FactId::Color,
                format!("BT.709 LIMITED {}", labels::SDR),
                Some(labels::ASSUMED),
            ),
        ];
    }
}
