//! View model builders for tests of the UI and of `app`. The data is synthetic.

use crate::labels;
use crate::model::*;

pub fn empty() -> ViewModel {
    ViewModel::default()
}

fn transport_at(position: f64, duration: f64) -> Transport {
    Transport {
        playing: false,
        speed: 1.0,
        position,
        duration,
        timecode: "01:00:12:05".into(),
        drop_frame: false,
        frame_number: Some(300),
        frame_approximate: false,
        frame_rate: Some(25.0),
        first_frame: 0.0,
        timecode_not_set: false,
        clock_time: false,
        still: false,
    }
}

/// `count` mono channels in `count` mono tracks, all healthy: peak -3 dBFS, true peak -4 dBTP.
pub fn mono_audio(count: usize) -> Audio {
    let channels = (1..=count)
        .map(|n| Channel {
            peak_dbfs: -3.0,
            rms_dbfs: -18.0,
            hold_dbfs: -3.0,
            highest_dbfs: -3.0,
            true_peak_dbtp: -4.0,
            ..Channel::new(n)
        })
        .collect();
    let tracks = (1..=count)
        .map(|n| Track {
            number: n,
            channel_count: 1,
            layout: "mono".into(),
        })
        .collect();
    Audio {
        channels,
        tracks,
        true_peak_limit_dbtp: -1.0,
        volume_db: 0.0,
        ..Audio::default()
    }
}

/// One 5.1 track.
pub fn surround_audio() -> Audio {
    let mut audio = mono_audio(6);
    audio.tracks = vec![Track {
        number: 1,
        channel_count: 6,
        layout: "5.1".into(),
    }];
    audio
}

pub fn loudness() -> Loudness {
    Loudness {
        source: "CH 1+2".into(),
        momentary_lufs: Some(-23.4),
        short_term_lufs: Some(-23.0),
        integrated_lufs: Some(-23.1),
        true_peak_dbtp: Some(-4.0),
        counted_from: Some(0.0),
    }
}

/// A healthy file: nothing amber or red anywhere.
pub fn normal_file() -> ViewModel {
    ViewModel {
        session: Session::File,
        top_bar: TopBar {
            name: "sample.mov".into(),
            path: "/synthetic/sample.mov".into(),
            summary: Some("MOV, 00:02:00, 1.2 GB".into()),
            ..TopBar::default()
        },
        picture: Picture::default(),
        transport: transport_at(12.0, 120.0),
        audio: surround_audio(),
        loudness: loudness(),
        tabs: Tabs {
            file: FileTab {
                rows: vec![
                    Row::new(labels::CONTAINER, Field::Header("MOV".into())),
                    Row::new(labels::REEL_NAME, Field::NotInHeader),
                ],
                measured: None,
                photo: Vec::new(),
            },
            ..Tabs::default()
        },
        ..ViewModel::default()
    }
}

/// 16 mono channels, a clip on channel 2 and no signal on channel 7.
pub fn faulty_file() -> ViewModel {
    let mut vm = normal_file();
    vm.audio = mono_audio(16);
    vm.audio.channels[1].clipped = true;
    vm.audio.channels[1].peak_dbfs = 0.0;
    vm.audio.channels[6].silent = true;
    vm.audio.channels[6].peak_dbfs = f32::NEG_INFINITY;
    vm.faults = vec![
        Fault::at(FaultKind::ChClip(2), 31.5),
        Fault::new(FaultKind::ChNoSignal(7)),
    ];
    vm.marks = vec![Mark {
        seconds: 31.5,
        level: Level::Warning,
    }];
    vm
}

const SYNTHETIC_MODE: crate::source::SourceMode = crate::source::SourceMode {
    width: 1280,
    height: 720,
    fps: 30.0,
    color: Some(crate::source::Color::Uyvy),
};

pub fn live() -> ViewModel {
    ViewModel {
        session: Session::Live,
        top_bar: TopBar {
            name: "Synthetic camera".into(),
            path: String::new(),
            summary: None,
            ..TopBar::default()
        },
        transport: Transport {
            timecode: "00:00:07:12".into(),
            clock_time: true,
            ..Transport::default()
        },
        sources: crate::source::Sources {
            list: vec![crate::source::Source {
                id: "synthetic".into(),
                kind: crate::source::SourceKind::Camera,
                name: "Synthetic camera".into(),
                formats: crate::source::Formats::Modes(vec![SYNTHETIC_MODE]),
                audio: Vec::new(),
                last_mode: None,
                default_audio: None,
                missing_audio: None,
                busy: false,
                playable: true,
            }],
            last: None,
            in_use: Some(crate::source::InUse {
                id: "synthetic".into(),
                name: "Synthetic camera".into(),
                mode: Some(SYNTHETIC_MODE),
                audio: None,
                size: None,
                rate: None,
                running: true,
            }),
            ..Default::default()
        },
        audio: mono_audio(2),
        loudness: loudness(),
        ..ViewModel::default()
    }
}

/// A file with no audio track. It is not a fault.
pub fn no_audio_file() -> ViewModel {
    let mut vm = normal_file();
    vm.audio = Audio::default();
    vm.loudness = Loudness::default();
    vm
}
