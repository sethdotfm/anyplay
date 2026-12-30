use anyplay_meters::targets::*;

#[test]
fn target_presets_have_the_published_values() {
    let r128 = Target::preset(Preset::R128);
    assert_eq!(
        (r128.integrated_lufs, r128.tolerance_lu, r128.true_peak_dbtp),
        (-23.0, 1.0, -1.0)
    );
    let atsc = Target::preset(Preset::Atsc);
    assert_eq!(
        (atsc.integrated_lufs, atsc.tolerance_lu, atsc.true_peak_dbtp),
        (-24.0, 2.0, -2.0)
    );
    let s14 = Target::preset(Preset::Streaming14);
    assert_eq!(
        (s14.integrated_lufs, s14.tolerance_lu, s14.true_peak_dbtp),
        (-14.0, 1.0, -1.0)
    );
    let s16 = Target::preset(Preset::Streaming16);
    assert_eq!(
        (s16.integrated_lufs, s16.tolerance_lu, s16.true_peak_dbtp),
        (-16.0, 1.0, -1.0)
    );
}

#[test]
fn custom_target_takes_integrated_tolerance_and_limit() {
    let t = Target::custom(-18.0, 0.5, -3.0);
    assert_eq!(
        (t.integrated_lufs, t.tolerance_lu, t.true_peak_dbtp),
        (-18.0, 0.5, -3.0)
    );
    assert_eq!(
        t.check(Some(-18.4), Some(-3.5)).integrated,
        Some(Status::Ok)
    );
    assert_eq!(t.check(Some(-17.4), None).integrated, Some(Status::Caution));
    // A tolerance below zero or a value that is not a number cannot make a target that fails
    // everything: the tolerance is zero and the others keep the R128 value.
    let bad = Target::custom(f64::NAN, -2.0, f64::INFINITY);
    assert_eq!(bad.tolerance_lu, 0.0);
    assert_eq!(bad.integrated_lufs, -23.0);
    assert_eq!(bad.true_peak_dbtp, -1.0);
}

#[test]
fn integrated_inside_tolerance_is_ok() {
    let t = Target::preset(Preset::R128);
    for v in [-23.0, -22.0, -24.0, -23.5, -22.04] {
        assert_eq!(t.check(Some(v), None).integrated, Some(Status::Ok), "{v}");
    }
}

#[test]
fn integrated_outside_tolerance_is_a_caution_with_a_label() {
    let t = Target::preset(Preset::R128);
    for v in [-21.9, -24.1, -14.0, -40.0] {
        let c = t.check(Some(v), None);
        assert_eq!(c.integrated, Some(Status::Caution), "{v}");
        assert_eq!(c.cautions(), vec![Caution::OutOfTarget], "{v}");
    }
    // ATSC allows 2 LU.
    let a = Target::preset(Preset::Atsc);
    assert_eq!(a.check(Some(-22.0), None).integrated, Some(Status::Ok));
    assert_eq!(a.check(Some(-21.9), None).integrated, Some(Status::Caution));
    assert_eq!(Caution::OutOfTarget.label(), "NOT IN TARGET");
}

#[test]
fn true_peak_over_the_limit_is_a_caution() {
    let t = Target::preset(Preset::R128);
    assert_eq!(t.check(None, Some(-1.0)).true_peak, Some(Status::Ok));
    assert_eq!(t.check(None, Some(-1.04)).true_peak, Some(Status::Ok));
    assert_eq!(t.check(None, Some(-0.9)).true_peak, Some(Status::Caution));
    assert_eq!(t.check(None, Some(1.2)).true_peak, Some(Status::Caution));
    let c = t.check(None, Some(-0.5));
    assert_eq!(c.cautions(), vec![Caution::TruePeakAboveLimit]);
    assert_eq!(Caution::TruePeakAboveLimit.label(), "PEAK ABOVE LIMIT");
    // Both can show at once, integrated first.
    let both = t.check(Some(-30.0), Some(0.0));
    assert_eq!(
        both.cautions(),
        vec![Caution::OutOfTarget, Caution::TruePeakAboveLimit]
    );
}

#[test]
fn a_missing_value_is_not_checked() {
    let c = Target::preset(Preset::R128).check(None, None);
    assert_eq!((c.integrated, c.true_peak), (None, None));
    assert!(c.cautions().is_empty());
    // No signal yet is minus infinity, and it is not a reading.
    let c = Target::preset(Preset::R128).check(Some(f64::NEG_INFINITY), Some(f64::NEG_INFINITY));
    assert_eq!((c.integrated, c.true_peak), (None, None));
}

#[test]
fn the_check_uses_the_one_decimal_that_the_meter_shows() {
    let t = Target::preset(Preset::R128);
    // These read -22.0, -24.0 and -1.0 on the meters.
    for v in [-21.96, -24.04] {
        assert_eq!(t.check(Some(v), None).integrated, Some(Status::Ok), "{v}");
    }
    assert_eq!(t.check(None, Some(-0.96)).true_peak, Some(Status::Ok));
    // These read -21.9 and -0.9.
    let c = t.check(Some(-21.94), Some(-0.94));
    assert_eq!(c.cautions().len(), 2);
}
