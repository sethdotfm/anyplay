//! Caption tracks on a real core: embedded and sidecar tracks list and render, and the style
//! options change the rendered caption. Media from `cargo xtask gen-media` (captions set): every
//! file has cues at 0.5-1.5 s, 2-3 s and 4-5 s.

mod common;

use anyplay_player::{Event, captions};
use anyplay_probe::{CaptionFormat, CaptionTrack};
use common::sw::Harness;
use common::*;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(15);
/// Inside the first cue.
const CUE_SECS: &str = "1.0";

/// Lets mpv finish a seek or a property change and draws the frames it asks for.
fn settle(h: &mut Harness) {
    let end = Instant::now() + Duration::from_millis(700);
    while Instant::now() < end {
        while h.core.next_event(Duration::ZERO).is_some() {}
        h.service();
        std::thread::sleep(Duration::from_millis(15));
    }
}

fn open_at_cue(name: &str) -> Harness {
    let mut h = Harness::open(name);
    h.core
        .command(&["seek", CUE_SECS, "absolute+exact"])
        .unwrap();
    let end = Instant::now() + PATIENCE;
    let mut seeking = false;
    loop {
        assert!(Instant::now() < end, "{name}: the seek did not finish");
        match h.core.next_event(Duration::from_millis(15)) {
            Some(Event::Seek) => seeking = true,
            Some(Event::PlaybackRestart) if seeking => break,
            _ => {}
        }
        h.service();
    }
    settle(&mut h);
    h
}

/// The first frame that `ready` accepts, or the last one: the caller's check then says what is
/// wrong. A busy runner can take longer than one `settle` to draw a caption.
fn frame_when(h: &mut Harness, ready: impl Fn(&[u8]) -> bool) -> Vec<u8> {
    let end = Instant::now() + PATIENCE;
    loop {
        settle(h);
        let f = h.pixels().to_vec();
        if ready(&f) || Instant::now() >= end {
            return f;
        }
    }
}

/// The frame with the track shown, once it differs from `hidden`.
fn shown_frame(h: &mut Harness, sid: u32, hidden: &[u8]) -> Vec<u8> {
    captions::select(&h.core, Some(sid), true).unwrap();
    captions::refill(&h.core).unwrap();
    let w = h.w;
    frame_when(h, |f| changed(hidden, f, w).0 > 200)
}

/// Waits for mpv to list a caption track, as it does for a sidecar some moments after `sub-add`.
fn tracks(h: &mut Harness, want: usize) -> Vec<CaptionTrack> {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let t = captions::tracks(&h.core);
        if t.len() >= want || Instant::now() >= end {
            return t;
        }
        settle(h);
    }
}

/// The frame with the track selected and hidden.
fn hidden_frame(h: &mut Harness, sid: u32) -> Vec<u8> {
    captions::select(&h.core, Some(sid), false).unwrap();
    settle(h);
    h.pixels().to_vec()
}

/// Pixels whose color differs clearly, with the mean row of those pixels.
fn changed(a: &[u8], b: &[u8], w: usize) -> (usize, f64) {
    let mut n = 0;
    let mut rows = 0;
    for (i, (pa, pb)) in a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .enumerate()
    {
        if (0..3).any(|c| pa[c].abs_diff(pb[c]) > 48) {
            n += 1;
            rows += i / w;
        }
    }
    (n, if n == 0 { 0.0 } else { rows as f64 / n as f64 })
}

/// Shows the only caption track of `h` and checks that a caption appears in the picture.
fn renders_a_cue(h: &mut Harness, track: &CaptionTrack) {
    let hidden = hidden_frame(h, track.id);
    let shown = shown_frame(h, track.id, &hidden);
    let (n, row) = changed(&hidden, &shown, h.w);
    assert!(n > 200, "no caption in the picture: {n} pixels changed");
    // A plain cue is in the lower half.
    assert!(row > h.h as f64 / 2.0, "caption at row {row} of {}", h.h);
}

fn one_embedded(name: &str, format: CaptionFormat, language: &str) {
    let _g = serial();
    let mut h = open_at_cue(name);
    let t = tracks(&mut h, 1);
    assert_eq!(t.len(), 1, "{name}: {t:?}");
    assert_eq!(t[0].format, Some(format));
    assert_eq!(t[0].language.as_deref(), Some(language));
    assert_eq!(t[0].sidecar, None);
    renders_a_cue(&mut h, &t[0]);
}

fn one_sidecar(name: &str, sidecar: &str, format: CaptionFormat) {
    let _g = serial();
    let mut h = open_at_cue(name);
    assert!(captions::tracks(&h.core).is_empty());
    captions::add(&h.core, &media(sidecar)).unwrap();
    let t = tracks(&mut h, 1);
    assert_eq!(t.len(), 1, "{sidecar}: {t:?}");
    assert_eq!(t[0].format, Some(format));
    assert_eq!(t[0].sidecar.as_deref(), Some(sidecar));
    renders_a_cue(&mut h, &t[0]);
}

#[test]
#[ignore = "long"]
fn srt_mkv_lists_a_track_and_renders_a_cue() {
    one_embedded("captions_srt.mkv", CaptionFormat::Srt, "eng");
}

#[test]
#[ignore = "long"]
fn movtext_mp4_lists_a_track_and_renders_a_cue() {
    one_embedded("captions_movtext.mp4", CaptionFormat::MovText, "fra");
}

#[test]
#[ignore = "long"]
fn ass_mkv_lists_a_track_and_renders_a_cue() {
    let _g = serial();
    let mut h = open_at_cue("captions_ass.mkv");
    let t = tracks(&mut h, 1);
    assert_eq!(t.len(), 1, "{t:?}");
    assert_eq!(t[0].format, Some(CaptionFormat::Ass));
    let hidden = hidden_frame(&mut h, t[0].id);
    let shown = shown_frame(&mut h, t[0].id, &hidden);
    let (n, row) = changed(&hidden, &shown, h.w);
    assert!(n > 200, "{n} pixels changed");
    // The cue has its own position near the top, and the default FILE position keeps it.
    assert!(row < h.h as f64 / 3.0, "caption at row {row} of {}", h.h);
}

#[test]
#[ignore = "long"]
fn scc_sidecar_loads_and_renders_a_cue() {
    one_sidecar("captions_scc.mp4", "captions_scc.scc", CaptionFormat::Scc);
}

#[test]
#[ignore = "long"]
fn vtt_sidecar_loads_and_renders_a_cue() {
    one_sidecar(
        "captions_vtt.mp4",
        "captions_vtt.vtt",
        CaptionFormat::WebVtt,
    );
}

#[test]
#[ignore = "long"]
fn style_settings_change_the_rendered_caption() {
    let _g = serial();
    let mut h = open_at_cue("captions_srt.mkv");
    let id = tracks(&mut h, 1)[0].id;
    let hidden = hidden_frame(&mut h, id);
    let white = shown_frame(&mut h, id, &hidden);
    // The test pattern has a yellow bar, which the BOX can cover: count new yellow only.
    let yellow = |p: &[u8; 4]| p[0] > 200 && p[1] > 200 && p[2] < 60;
    let new_yellow = |f: &[u8]| {
        f.as_chunks::<4>()
            .0
            .iter()
            .zip(hidden.as_chunks::<4>().0)
            .filter(|(p, was)| yellow(p) && !yellow(was))
            .count()
    };
    let style = |k: &str, v: &str| (k.to_owned(), v.to_owned());
    captions::apply_style(
        &h.core,
        &[
            style("sub-color", "#FFFF00"),
            style("sub-scale", "2"),
            style("sub-border-style", "background-box"),
            style("sub-back-color", "#FF000000"),
        ],
    )
    .unwrap();
    let styled = frame_when(&mut h, |f| new_yellow(f) > new_yellow(&white) + 100);
    assert!(new_yellow(&styled) > new_yellow(&white) + 100);
    // Scale 2 and a box cover more of the picture than the plain caption.
    let (plain, _) = changed(&hidden, &white, h.w);
    let (big, _) = changed(&hidden, &styled, h.w);
    assert!(big > plain * 2, "styled {big} against plain {plain}");
}

#[test]
#[ignore = "long"]
fn position_top_moves_the_caption_up() {
    let _g = serial();
    let mut h = open_at_cue("captions_srt.mkv");
    let id = tracks(&mut h, 1)[0].id;
    let hidden = hidden_frame(&mut h, id);
    let bottom = shown_frame(&mut h, id, &hidden);
    let options: Vec<(String, String)> = [
        ("sub-ass-override", "force"),
        ("sub-align-y", "top"),
        ("sub-use-margins", "no"),
        ("sub-margin-y", "36"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    captions::apply_style(&h.core, &options).unwrap();
    let (w, middle) = (h.w, h.h as f64 / 2.0);
    let top = frame_when(&mut h, |f| {
        let (n, row) = changed(&hidden, f, w);
        n > 200 && row < middle
    });
    let (_, low) = changed(&hidden, &bottom, h.w);
    let (n, high) = changed(&hidden, &top, h.w);
    assert!(n > 200);
    assert!(
        low > h.h as f64 / 2.0 && high < h.h as f64 / 2.0,
        "{low} then {high}"
    );
}

/// The window draws only when mpv has a new frame, so a change while paused must raise one.
#[test]
#[ignore = "long"]
fn a_caption_change_while_paused_raises_a_new_frame() {
    let _g = serial();
    let mut h = open_at_cue("captions_srt.mkv");
    let id = tracks(&mut h, 1)[0].id;
    captions::select(&h.core, Some(id), false).unwrap();
    settle(&mut h);
    assert_eq!(h.core.property_bool("pause"), Some(true));
    for visible in [true, false] {
        captions::select(&h.core, Some(id), visible).unwrap();
        let end = Instant::now() + Duration::from_secs(2);
        while !h.service() {
            assert!(Instant::now() < end, "no new frame for visible={visible}");
            while h.core.next_event(Duration::ZERO).is_some() {}
            std::thread::sleep(Duration::from_millis(5));
        }
        settle(&mut h);
    }
}

/// The box around the pixels that the caption changes.
fn caption_box(hidden: &[u8], shown: &[u8], w: usize) -> [usize; 4] {
    let mut b = [usize::MAX, usize::MAX, 0, 0];
    for (i, (a, c)) in hidden
        .as_chunks::<4>()
        .0
        .iter()
        .zip(shown.as_chunks::<4>().0)
        .enumerate()
    {
        if (0..3).any(|k| a[k].abs_diff(c[k]) > 48) {
            let (x, y) = (i % w, i / w);
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
    }
    b
}

#[test]
#[ignore = "long"]
fn zoom_and_pan_leave_the_caption_in_place() {
    let _g = serial();
    // A plain cue, and an ASS cue with its own position in the picture.
    for name in ["captions_srt.mkv", "captions_ass.mkv"] {
        let mut h = open_at_cue(name);
        let id = tracks(&mut h, 1)[0].id;
        // As the app sets it: the caption area is the picture, not the window.
        h.core.set_property("sub-use-margins", "no").unwrap();
        // A gray picture, so that only the caption differs between two frames.
        h.core.set_property("saturation", "-100").unwrap();
        h.core.set_property("contrast", "-100").unwrap();
        let mut boxes = Vec::new();
        for (zoom, center) in [(1.0, (0.5, 0.5)), (3.0, (0.5, 0.5)), (8.0, (0.2, 0.7))] {
            anyplay_player::framing::apply(&h.core, zoom, center).unwrap();
            let hidden = hidden_frame(&mut h, id);
            let shown = shown_frame(&mut h, id, &hidden);
            boxes.push(caption_box(&hidden, &shown, h.w));
        }
        for b in &boxes[1..] {
            for (at_fit, zoomed) in boxes[0].iter().zip(b) {
                assert!(at_fit.abs_diff(*zoomed) <= 2, "{name}: {boxes:?}");
            }
        }
    }
}

/// mpv reads the file again for a new track. A seek that comes before that read starts must keep
/// its own first packet, the keyframe: this file has one, so without it the picture is the last one.
#[test]
#[ignore = "long"]
fn a_seek_just_after_a_caption_track_pick_lands_in_its_place() {
    let mut h = open_at_cue("captions_two.mkv");
    for round in 0..200 {
        let sid = (1 + round % 2).to_string();
        let to = if round % 4 < 2 { 2.0 } else { 1.0 };
        // Async, so that mpv takes the seek at once after the track.
        for command in [
            ["set", "sid", &sid],
            ["seek", &to.to_string(), "absolute+exact"],
        ] {
            h.core.command_async(&command).unwrap();
        }
        let end = Instant::now() + PATIENCE;
        loop {
            match h.core.next_event(Duration::from_millis(5)) {
                Some(Event::PlaybackRestart) => break,
                _ => assert!(Instant::now() < end, "round {round}: no picture"),
            }
            h.service();
        }
        let at = h.core.property_f64("time-pos");
        assert!(
            at.is_some_and(|at| (at - to).abs() < 0.05),
            "round {round}: at {at:?}, not {to}"
        );
    }
}
