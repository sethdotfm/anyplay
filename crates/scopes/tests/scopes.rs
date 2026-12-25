use anyplay_scopes::*;

/// A frame of `w` x `h` pixels from a function of the column and the row.
fn frame_of(w: usize, h: usize, f: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            rgb.extend_from_slice(&f(x, y));
        }
    }
    rgb
}

fn frame(w: usize, h: usize, rgb: &[u8]) -> Frame<'_> {
    Frame::new(w, h, rgb).unwrap()
}

#[test]
fn waveform_bins_a_ramp_to_a_diagonal() {
    let rgb = frame_of(256, 4, |x, _| [x as u8; 3]);
    let wf = waveform_luma(&frame(256, 4, &rgb), Matrix::Bt709, 256);
    for x in 0..256 {
        // Each column holds its own level, once for each of the 4 rows.
        assert_eq!(wf.count(x, x), 4, "column {x}");
        let total: u32 = (0..LEVELS).map(|l| wf.count(x, l)).sum();
        assert_eq!(total, 4, "column {x} has only its own level");
    }
}

#[test]
fn waveform_luma_uses_the_probe_matrix() {
    let rgb = frame_of(1, 1, |_, _| [0, 255, 0]);
    let f = frame(1, 1, &rgb);
    let bt709 = waveform_luma(&f, Matrix::Bt709, 1);
    let bt601 = waveform_luma(&f, Matrix::Bt601, 1);
    // Y = Kg * 255: 0.7152 for BT.709 and 0.587 for BT.601.
    assert_eq!(bt709.count(0, 182), 1);
    assert_eq!(bt601.count(0, 150), 1);
    assert_eq!(Matrix::from_tag("smpte170m"), Matrix::Bt601);
    assert_eq!(Matrix::from_tag("bt470bg"), Matrix::Bt601);
    assert_eq!(Matrix::from_tag("bt709"), Matrix::Bt709);
    assert_eq!(Matrix::from_tag("bt2020nc"), Matrix::Bt2020);
    // An unknown or missing tag is BT.709, as the player assumes.
    assert_eq!(Matrix::from_tag("unknown"), Matrix::Bt709);
}

#[test]
fn waveform_parade_splits_r_g_b() {
    // Left pixel pure red, right pixel pure blue.
    let rgb = frame_of(2, 1, |x, _| if x == 0 { [255, 0, 0] } else { [0, 0, 255] });
    let p = waveform_parade(&frame(2, 1, &rgb), 2);
    assert_eq!(p.r.count(0, 255), 1);
    assert_eq!(p.r.count(1, 0), 1);
    assert_eq!(p.g.count(0, 0), 1);
    assert_eq!(p.g.count(1, 0), 1);
    assert_eq!(p.b.count(0, 0), 1);
    assert_eq!(p.b.count(1, 255), 1);
}

#[test]
fn vectorscope_puts_pure_red_at_the_red_target() {
    let rgb = frame_of(1, 1, |_, _| [255, 0, 0]);
    for m in [Matrix::Bt601, Matrix::Bt709, Matrix::Bt2020] {
        let v = vectorscope(&frame(1, 1, &rgb), m);
        let (x, y) = target_bin(m, Target::Red, 100);
        assert_eq!(v.count(x, y), 1, "{m:?}");
        // Red has the highest Cr: it is in the upper half.
        assert!(y > VECTOR_SIZE / 2 && x < VECTOR_SIZE / 2 + 1, "{m:?}");
    }
    // Grey is at the centre.
    let grey = frame_of(1, 1, |_, _| [128; 3]);
    let v = vectorscope(&frame(1, 1, &grey), Matrix::Bt709);
    assert_eq!(v.count(VECTOR_CENTER, VECTOR_CENTER), 1);
}

#[test]
fn vectorscope_marks_75_and_100_percent_targets() {
    let marks = graticule(Matrix::Bt709);
    assert_eq!(marks.len(), 12);
    for t in Target::ALL {
        for pct in [75, 100] {
            assert!(
                marks.iter().any(|m| m.target == t && m.percent == pct),
                "{t:?} {pct}"
            );
        }
    }
    // A 75% target lies on the line from the centre to the 100% target, at 3/4 of the way.
    let full = marks
        .iter()
        .find(|m| m.target == Target::Green && m.percent == 100)
        .unwrap();
    let part = marks
        .iter()
        .find(|m| m.target == Target::Green && m.percent == 75)
        .unwrap();
    assert!((part.cb - 0.75 * full.cb).abs() < 1e-6);
    assert!((part.cr - 0.75 * full.cr).abs() < 1e-6);
}

#[test]
fn vectorscope_draws_the_skin_tone_line() {
    let line = skin_tone_line();
    let angle = line.cr.atan2(line.cb).to_degrees();
    assert!((angle - 123.0).abs() < 0.5, "angle {angle}");
    // It falls between the red and the yellow targets.
    let marks = graticule(Matrix::Bt709);
    let ang = |t| {
        let m = marks
            .iter()
            .find(|m| m.target == t && m.percent == 100)
            .unwrap();
        m.cr.atan2(m.cb).to_degrees()
    };
    assert!(angle > ang(Target::Red) && angle < ang(Target::Yellow));
    // The end is inside the scope.
    assert!(line.cb.abs() <= 0.5 && line.cr.abs() <= 0.5);
}

#[test]
fn histogram_counts_every_pixel_once() {
    let rgb = frame_of(7, 5, |x, y| [(x * 30) as u8, (y * 50) as u8, 200]);
    let h = histogram(&frame(7, 5, &rgb), Matrix::Bt709);
    for (name, bins) in [("r", &h.r), ("g", &h.g), ("b", &h.b), ("luma", &h.luma)] {
        assert_eq!(bins.iter().sum::<u32>(), 35, "{name}");
    }
    assert_eq!(h.b[200], 35);
}

#[test]
fn scopes_use_limited_range_scale_for_limited_input() {
    let limited = Scale::new(SignalRange::Limited);
    assert_eq!(limited.code_at_ire(0.0), 16);
    assert_eq!(limited.code_at_ire(100.0), 235);
    assert_eq!(limited.code_at_level(0), 16);
    assert_eq!(limited.code_at_level(255), 235);
    let full = Scale::new(SignalRange::Full);
    assert_eq!(full.code_at_ire(0.0), 0);
    assert_eq!(full.code_at_ire(100.0), 255);
    assert_eq!(full.code_at_level(255), 255);
    // The same IRE sits at the same height in both ranges.
    assert!((limited.ire_at_level(255) - 100.0).abs() < 1e-4);
    assert!((full.ire_at_level(128) - 50.2).abs() < 0.1);
    assert_eq!(SignalRange::from_tag("tv"), SignalRange::Limited);
    assert_eq!(SignalRange::from_tag("pc"), SignalRange::Full);
    // mpv says "full" and "limited".
    assert_eq!(SignalRange::from_tag("full"), SignalRange::Full);
    assert_eq!(SignalRange::from_tag("limited"), SignalRange::Limited);
    assert_eq!(SignalRange::from_tag("unknown"), SignalRange::Limited);
}

#[test]
fn analyze_runs_only_while_a_scope_is_visible() {
    let rgb = frame_of(2, 2, |_, _| [10, 20, 30]);
    let grabs = std::cell::Cell::new(0);
    let mut grab = || {
        grabs.set(grabs.get() + 1);
        Some(Frame::new(2, 2, &rgb).unwrap())
    };
    let hidden = analyze(
        false,
        Matrix::Bt709,
        ScopeKind::Waveform,
        TraceMode::Mono,
        2,
        &mut grab,
    );
    assert!(hidden.is_none());
    assert_eq!(grabs.get(), 0, "a hidden scope must not read the frame");
    let shown = analyze(
        true,
        Matrix::Bt709,
        ScopeKind::Waveform,
        TraceMode::Mono,
        2,
        &mut grab,
    );
    assert!(matches!(shown, Some(ScopeData::Waveform(_))));
    assert_eq!(grabs.get(), 1);
}

#[test]
fn analyze_makes_only_the_data_of_the_chosen_kind() {
    let rgb = frame_of(2, 2, |_, _| [10, 20, 30]);
    let mut grab = || Some(Frame::new(2, 2, &rgb).unwrap());
    type Is = fn(&ScopeData) -> bool;
    let cases: [(ScopeKind, Is); 3] = [
        (ScopeKind::Parade, |d| matches!(d, ScopeData::Parade(_))),
        (ScopeKind::Vectorscope, |d| {
            matches!(d, ScopeData::Vectorscope(_))
        }),
        (ScopeKind::Histogram, |d| {
            matches!(d, ScopeData::Histogram(_))
        }),
    ];
    for (kind, ok) in cases {
        let d = analyze(true, Matrix::Bt709, kind, TraceMode::Mono, 2, &mut grab).unwrap();
        assert!(ok(&d), "{kind:?}");
    }
}

#[test]
fn frame_rejects_a_wrong_length_and_decimate_keeps_the_ratio() {
    assert!(Frame::new(2, 2, &[0; 11]).is_none());
    assert!(Frame::new(0, 2, &[]).is_none());
    let rgb = frame_of(1920, 1080, |x, _| [(x % 256) as u8; 3]);
    let big = frame(1920, 1080, &rgb);
    let small = big.decimate(480, 270);
    assert_eq!((small.width, small.height), (480, 270));
    assert_eq!(small.rgb.len(), 480 * 270 * 3);
    // A frame already smaller than the limit is not changed.
    let tiny = frame(4, 4, &rgb[..48]).decimate(480, 270);
    assert_eq!((tiny.width, tiny.height), (4, 4));
}

#[test]
fn waveform_color_sums_give_the_mean() {
    // Two colors with the same BT.709 luma (79): one bin, two pixels, mean (17, 100, 50).
    let rgb = frame_of(
        2,
        1,
        |x, _| if x == 0 { [0, 100, 100] } else { [34, 100, 0] },
    );
    let f = frame(2, 1, &rgb);
    let w = waveform_luma_color(&f, Matrix::Bt709, 1);
    assert_eq!(w.count(0, 79), 2);
    assert_eq!(w.mean_rgb(0, 79), Some([17, 100, 50]));
    // An empty bin has no color, and the MONO waveform keeps none at all.
    assert_eq!(w.mean_rgb(0, 0), None);
    assert_eq!(w.mean_rgb(5, 79), None);
    let mono = waveform_luma(&f, Matrix::Bt709, 1);
    assert_eq!(mono.count(0, 79), 2);
    assert_eq!(mono.mean_rgb(0, 79), None);
    // The counts of both modes agree.
    for level in 0..LEVELS {
        assert_eq!(w.count(0, level), mono.count(0, level));
    }
    // `analyze` sums the color only in COLOR.
    let mut grab = || Some(frame(2, 1, &rgb));
    let Some(ScopeData::Waveform(c)) = analyze(
        true,
        Matrix::Bt709,
        ScopeKind::Waveform,
        TraceMode::Color,
        1,
        &mut grab,
    ) else {
        panic!("no waveform")
    };
    assert_eq!(c.mean_rgb(0, 79), Some([17, 100, 50]));
}

#[test]
fn one_reduced_frame_feeds_every_scope() {
    let rgb = frame_of(4, 2, |x, _| [(x * 60) as u8, 20, 200]);
    let grabs = std::cell::Cell::new(0);
    let mut grab = || {
        grabs.set(grabs.get() + 1);
        Some(Frame::new(4, 2, &rgb).unwrap())
    };
    for mode in [TraceMode::Mono, TraceMode::Color] {
        grabs.set(0);
        let all = analyze_all(true, Matrix::Bt709, &ScopeKind::ALL, mode, 4, &mut grab);
        assert_eq!(grabs.get(), 1, "one frame for all four scopes");
        let kinds: Vec<ScopeKind> = all.iter().map(ScopeData::kind).collect();
        assert_eq!(kinds, ScopeKind::ALL);
        // Each entry is what the scope alone would bin from that frame.
        for (kind, data) in ScopeKind::ALL.into_iter().zip(&all) {
            let alone = analyze(true, Matrix::Bt709, kind, mode, 4, &mut grab).unwrap();
            assert_eq!(&alone, data, "{kind:?} {mode:?}");
        }
    }
    // Two of the four, in the order asked.
    grabs.set(0);
    let two = analyze_all(
        true,
        Matrix::Bt709,
        &[ScopeKind::Histogram, ScopeKind::Waveform],
        TraceMode::Mono,
        4,
        &mut grab,
    );
    assert_eq!(grabs.get(), 1);
    assert_eq!(
        two.iter().map(ScopeData::kind).collect::<Vec<_>>(),
        [ScopeKind::Histogram, ScopeKind::Waveform]
    );
    // No frame: no data, and no panic.
    let mut none = || None;
    assert!(
        analyze_all(
            true,
            Matrix::Bt709,
            &ScopeKind::ALL,
            TraceMode::Mono,
            4,
            &mut none
        )
        .is_empty()
    );
}

#[test]
fn no_frame_read_with_no_scope_on_screen() {
    let rgb = frame_of(2, 2, |_, _| [10, 20, 30]);
    let grabs = std::cell::Cell::new(0);
    let mut grab = || {
        grabs.set(grabs.get() + 1);
        Some(Frame::new(2, 2, &rgb).unwrap())
    };
    let hidden = analyze_all(
        false,
        Matrix::Bt709,
        &ScopeKind::ALL,
        TraceMode::Color,
        2,
        &mut grab,
    );
    assert!(hidden.is_empty());
    let empty = analyze_all(true, Matrix::Bt709, &[], TraceMode::Color, 2, &mut grab);
    assert!(empty.is_empty());
    assert_eq!(grabs.get(), 0, "no scope on screen reads no frame");
}

#[test]
fn bt2020_uses_its_own_weights() {
    let green = frame_of(1, 1, |_, _| [0, 255, 0]);
    let f = frame(1, 1, &green);
    // Kg is 0.6780 for BT.2020 and 0.587 for BT.601.
    assert_eq!(waveform_luma(&f, Matrix::Bt2020, 1).count(0, 173), 1);
    assert_eq!(histogram(&f, Matrix::Bt2020).luma[173], 1);
    assert_eq!(histogram(&f, Matrix::Bt601).luma[150], 1);
}

#[test]
fn red_target_has_the_published_chroma() {
    // Cb = -Kr / (2 (1 - Kb)), Cr = 0.5.
    for (m, cb) in [
        (Matrix::Bt601, -0.1687),
        (Matrix::Bt709, -0.1146),
        (Matrix::Bt2020, -0.1396),
    ] {
        let marks = graticule(m);
        let red = marks
            .iter()
            .find(|k| k.target == Target::Red && k.percent == 100)
            .unwrap();
        assert!((red.cb - cb).abs() < 1e-3, "{m:?} {}", red.cb);
        assert!((red.cr - 0.5).abs() < 1e-3, "{m:?} {}", red.cr);
    }
}

#[test]
fn histogram_keeps_the_channels_apart() {
    let rgb = frame_of(3, 1, |_, _| [10, 20, 30]);
    let h = histogram(&frame(3, 1, &rgb), Matrix::Bt709);
    assert_eq!((h.r[10], h.g[20], h.b[30]), (3, 3, 3));
}

#[test]
fn waveform_spreads_a_wide_frame_over_all_columns() {
    let rgb = frame_of(512, 1, |x, _| [(x / 2) as u8; 3]);
    let f = frame(512, 1, &rgb);
    let mono = waveform_luma(&f, Matrix::Bt709, 256);
    let color = waveform_luma_color(&f, Matrix::Bt709, 256);
    for x in 0..256 {
        assert_eq!((mono.count(x, x), color.count(x, x)), (2, 2), "column {x}");
    }
}

#[test]
fn decimate_covers_the_whole_picture() {
    // Red follows the column and green the row.
    let rgb = frame_of(1920, 1080, |x, y| {
        [(x * 255 / 1919) as u8, (y * 255 / 1079) as u8, 0]
    });
    let small = frame(1920, 1080, &rgb).decimate(480, 270);
    for (x, y) in [(0, 0), (240, 135), (479, 0), (0, 269), (479, 269)] {
        let p = &small.rgb[(y * 480 + x) * 3..][..2];
        let want = [x as f32 * 255.0 / 480.0, y as f32 * 255.0 / 270.0];
        for (got, want) in p.iter().zip(want) {
            assert!((f32::from(*got) - want).abs() <= 1.5, "{x},{y}: {p:?}");
        }
    }
}
