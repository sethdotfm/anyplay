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
