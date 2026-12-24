//! What the meters and the loudness cells say during real playback of generated files.

mod common;

use anyplay_app::transport::Cmd;
use anyplay_ui::action::Action;
use common::rig::{LIMIT, Rig};

/// Over full scale for 2 s, then quiet.
const LOUD_THEN_QUIET: &str = "aevalsrc='if(lt(t,2),1.4,0.01)*sin(1000*2*PI*t)':s=48000:d=8";

#[test]
#[ignore = "long"]
fn in_during_play_counts_only_what_follows() {
    let mut r = Rig::av("in.mkv", 8, LOUD_THEN_QUIET, &["-ac", "2"]);
    r.command(Cmd::Play);
    r.play_to(3.5);
    r.session.range_action(&Action::MarkIn);
    r.play_to(5.5);
    let after = r.loudness();
    assert!(
        after.integrated_lufs.is_some_and(|l| l < -30.0),
        "{after:?}"
    );
    assert!(after.true_peak_dbtp.is_some_and(|p| p < -30.0), "{after:?}");
}

#[test]
#[ignore = "long"]
fn in_during_play_in_a_long_gop_does_not_stop_momentary_loudness() {
    let gop = &["-ac", "2", "-g", "250"];
    let mut r = Rig::av("in-gop.mkv", 8, LOUD_THEN_QUIET, gop);
    r.command(Cmd::Play);
    r.play_to(3.5);
    r.session.range_action(&Action::MarkIn);
    let mut gap = false;
    assert!(r.run_until_view(LIMIT, |s, l| {
        gap |= l.momentary_lufs.is_none();
        s.transport().position >= 5.5
    }));
    assert!(!gap, "the measuring started again");
    let after = r.loudness();
    assert!(
        after
            .integrated_lufs
            .is_some_and(|l| (-44.0..-42.0).contains(&l)),
        "{after:?}"
    );
    assert!(after.true_peak_dbtp.is_some_and(|p| p < -30.0), "{after:?}");
}

#[test]
#[ignore = "long"]
fn reset_counts_integrated_loudness_and_true_peak_again() {
    // One mono track measures the monitor mix, a stereo track measures itself.
    for (name, more) in [("reset1.mkv", &[][..]), ("reset2.mkv", &["-ac", "2"])] {
        let mut r = Rig::av(name, 8, LOUD_THEN_QUIET, more);
        r.command(Cmd::Play);
        r.play_to(3.5);
        let before = r.loudness();
        assert!(
            before.true_peak_dbtp.is_some_and(|p| p > -1.0),
            "{before:?}"
        );
        r.session.reset_meters();
        r.play_to(5.5);
        let after = r.loudness();
        assert!(after.true_peak_dbtp.is_some_and(|p| p < -30.0), "{after:?}");
        assert!(
            after.integrated_lufs.is_some_and(|l| l < -30.0),
            "{after:?}"
        );
        assert!(after.counted_from.is_some_and(|t| t > 3.0), "{after:?}");
    }
}

#[test]
#[ignore = "long"]
fn a_clip_just_after_a_pause_is_found() {
    // One full scale burst at 3.00 s, 20 ms long, in a quiet tone.
    let tone = "aevalsrc='if(between(t,3,3.02),1,0.05)*sin(1000*2*PI*t)':s=48000:d=6";
    let mut r = Rig::av("burst.mkv", 6, tone, &[]);
    r.command(Cmd::Play);
    r.play_to(2.7);
    r.command(Cmd::Pause);
    r.run_until(0.5, |_| false);
    let paused = r.session.transport().position;
    assert!(paused < 3.0, "paused at {paused}, after the burst");
    r.command(Cmd::Play);
    r.play_to(4.0);
    let highest = r.highest();
    assert!(
        highest > -0.2,
        "paused at {paused}: highest peak {highest} dBFS"
    );
}

#[test]
#[ignore = "long"]
fn loudness_stays_at_the_end_of_the_file() {
    let tone = "aevalsrc='0.1*sin(1000*2*PI*t)':s=48000:d=3";
    let mut r = Rig::av("end.mkv", 3, tone, &[]);
    r.command(Cmd::Play);
    assert!(r.run_until(LIMIT, |s| s.transport().playing));
    assert!(r.run_until(LIMIT, |s| !s.transport().playing));
    r.run_until(0.5, |_| false);
    let shown = r.loudness();
    assert!(shown.integrated_lufs.is_some(), "{shown:?}");
}

#[test]
#[ignore = "long"]
fn loudness_after_a_seek_does_not_count_the_sound_before_it() {
    // One keyframe at 0: mpv reads from the keyframe for an exact seek.
    let gop = &["-ac", "2", "-g", "250"];
    let mut r = Rig::av("gop.mkv", 8, LOUD_THEN_QUIET, gop);
    r.command(Cmd::SeekTo(4.0));
    r.run_until(1.0, |_| false);
    r.command(Cmd::Play);
    r.play_to(6.0);
    let after = r.loudness();
    assert!(
        after.integrated_lufs.is_some_and(|l| l < -30.0),
        "{after:?}"
    );
    assert!(after.true_peak_dbtp.is_some_and(|p| p < -30.0), "{after:?}");
}

#[test]
#[ignore = "long"]
fn momentary_loudness_ends_with_the_sound() {
    let tone = "aevalsrc='0.1*sin(1000*2*PI*t)':s=48000:d=2";
    let mut r = Rig::av("short-sound.mkv", 9, tone, &[]);
    r.command(Cmd::Play);
    r.play_to(1.5);
    assert!(r.loudness().momentary_lufs.is_some());
    r.play_to(6.0);
    let at = r.session.transport();
    assert!(
        at.playing && at.position < 8.5,
        "not in the picture alone: {at:?}"
    );
    let shown = r.loudness();
    assert!(shown.momentary_lufs.is_none_or(|l| l < -40.0), "{shown:?}");
    assert!(shown.integrated_lufs.is_some(), "{shown:?}");
}

#[test]
#[ignore = "long"]
fn a_pause_keeps_the_loudness_cells() {
    let tone = "aevalsrc='0.1*sin(1000*2*PI*t)':s=48000:d=12";
    let mut r = Rig::av("pause.mkv", 12, tone, &["-ac", "2"]);
    r.command(Cmd::Play);
    r.play_to(4.0);
    r.command(Cmd::Pause);
    let mut blank = false;
    let mut see = |l: &anyplay_ui::model::Loudness| {
        blank |= l.momentary_lufs.is_none()
            || l.short_term_lufs.is_none()
            || l.integrated_lufs.is_none()
            || l.true_peak_dbtp.is_none();
    };
    r.run_until_view(1.0, |_, l| {
        see(l);
        false
    });
    r.command(Cmd::Play);
    r.run_until_view(LIMIT, |s, l| {
        see(l);
        s.transport().position >= 6.0
    });
    assert!(!blank, "{:?}", r.loudness());
    assert!(r.loudness().counted_from.is_some_and(|t| t < 0.1));
}

/// One keyframe at 0, so each pass reads the loud start again.
#[test]
#[ignore = "long"]
fn each_pass_of_a_loop_counts_only_the_range() {
    let mut r = Rig::av("loop.mkv", 8, LOUD_THEN_QUIET, &["-ac", "2", "-g", "250"]);
    r.command(Cmd::SeekTo(3.0));
    assert!(r.run_until(LIMIT, |s| (s.transport().position - 3.0).abs() < 0.1));
    r.session.range_action(&Action::MarkIn);
    r.command(Cmd::SeekTo(5.0));
    assert!(r.run_until(LIMIT, |s| (s.transport().position - 5.0).abs() < 0.1));
    r.session.range_action(&Action::MarkOut);
    r.command(Cmd::Play);
    let (mut passes, mut last, mut loud, mut read) = (0, 0.0, None, false);
    let ended = r.run_until_view(LIMIT, |s, l| {
        let at = s.transport().position;
        passes += u32::from(at < last - 1.0);
        last = at;
        read |= passes == 2 && l.integrated_lufs.is_some();
        if l.integrated_lufs.is_some_and(|i| i > -30.0)
            || l.true_peak_dbtp.is_some_and(|p| p > -30.0)
        {
            loud.get_or_insert((at, l.clone()));
        }
        passes == 3
    });
    assert!(ended, "{passes} passes");
    assert!(read, "no value in a pass");
    assert!(loud.is_none(), "{loud:?}");
}

#[test]
#[ignore = "long"]
fn a_play_after_a_reverse_play_finds_a_clip_near_the_stop() {
    let tone = "aevalsrc='if(between(t,3,3.02),1,0.05)*sin(1000*2*PI*t)':s=48000:d=8";
    let mut r = Rig::av("reverse.mkv", 8, tone, &[]);
    r.command(Cmd::SeekTo(3.6));
    assert!(r.run_until(LIMIT, |s| (s.transport().position - 3.6).abs() < 0.1));
    r.command(Cmd::PlayBackward);
    assert!(r.run_until(LIMIT, |s| s.transport().position < 2.95));
    r.command(Cmd::Pause);
    r.run_until(0.5, |_| false);
    r.session.reset_meters();
    let stopped = r.session.transport().position;
    r.command(Cmd::Play);
    r.play_to(4.0);
    assert!(r.highest() > -0.2, "stopped at {stopped}: {}", r.highest());
}
