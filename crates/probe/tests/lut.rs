use anyplay_probe::{CubeError, LutSource, LutState, Transform, parse_cube};
use std::path::Path;

/// A 2x2x2 cube that inverts each channel.
const INVERT: &str = "# an inverting LUT\nTITLE \"Invert\"\nLUT_3D_SIZE 2\n\
1 1 1\n0 1 1\n1 0 1\n0 0 1\n1 1 0\n0 1 0\n1 0 0\n0 0 0\n";

#[test]
fn cube_parser_reads_a_valid_lut() {
    let c = parse_cube(INVERT).unwrap();
    assert_eq!(c.size, 2);
    assert_eq!(c.title.as_deref(), Some("Invert"));
    assert_eq!(c.table.len(), 8);
    // Red changes fastest: the second row is red 1 of 2.
    assert_eq!(c.table[0], [1.0, 1.0, 1.0]);
    assert_eq!(c.table[1], [0.0, 1.0, 1.0]);
    assert_eq!(c.table[7], [0.0, 0.0, 0.0]);
    // Comments, blank lines, DOMAIN lines and Windows line ends are fine.
    let crlf = INVERT.replace('\n', "\r\n").replace(
        "LUT_3D_SIZE 2",
        "DOMAIN_MIN 0 0 0\r\nDOMAIN_MAX 1 1 1\r\n\r\nLUT_3D_SIZE 2",
    );
    assert_eq!(parse_cube(&crlf).unwrap().table, c.table);
    // A built-in table round trips through its own text.
    let t = Transform::SLog3.cube(5);
    assert_eq!(parse_cube(&t.to_text()).unwrap().table.len(), 125);
}

#[test]
fn cube_parser_reads_a_byte_order_mark_and_the_keywords_of_other_writers() {
    let want = parse_cube(INVERT).unwrap();
    let marked = format!(
        "\u{feff}{}",
        INVERT.trim_start_matches("# an inverting LUT\n")
    );
    assert_eq!(parse_cube(&marked).unwrap(), want);
    // Resolve writes the range with a digit in the keyword.
    let ranged = INVERT.replace(
        "LUT_3D_SIZE 2\n",
        "LUT_3D_SIZE 2\nLUT_3D_INPUT_RANGE 0.0 1.0\n",
    );
    assert_eq!(parse_cube(&ranged).unwrap(), want);
    let extra = INVERT.replace("LUT_3D_SIZE 2\n", "LUT_3D_SIZE 2\nVENDOR_KEY2 abc\n");
    assert_eq!(parse_cube(&extra).unwrap(), want);
}

#[test]
fn cube_text_keeps_the_domain_and_drops_other_keywords() {
    let text = INVERT.replace(
        "LUT_3D_SIZE 2\n",
        "DOMAIN_MIN 0 0 0\nDOMAIN_MAX 4 5 6.5\nLUT_3D_SIZE 2\nVENDOR abc\n",
    );
    let c = parse_cube(&text).unwrap();
    assert_eq!(c.domain, [[0.0; 3], [4.0, 5.0, 6.5]]);
    let out = c.to_text();
    assert!(!out.contains("VENDOR"));
    // The lut3d filter reads the domain only after the size.
    assert!(out.find("LUT_3D_SIZE").unwrap() < out.find("DOMAIN_MAX 4 5 6.5").unwrap());
    assert_eq!(parse_cube(&out).unwrap(), c);
    let range = INVERT.replace("LUT_3D_SIZE 2\n", "LUT_3D_SIZE 2\nLUT_3D_INPUT_RANGE 0 8\n");
    assert_eq!(parse_cube(&range).unwrap().domain, [[0.0; 3], [8.0; 3]]);
    // Every digit of the table stays.
    let fine = INVERT.replacen("1 1 1\n", "0.12345679 1e-9 1\n", 1);
    let fine = parse_cube(&fine).unwrap();
    assert_eq!(parse_cube(&fine.to_text()).unwrap(), fine);
}

#[test]
fn cube_parser_rejects_a_bad_domain() {
    for bad in [
        "DOMAIN_MAX 1 1",
        "DOMAIN_MAX a b c",
        "LUT_3D_INPUT_RANGE 0",
        "LUT_3D_INPUT_RANGE 1 0",
        "DOMAIN_MIN 1 0 0",
    ] {
        let text = INVERT.replace("LUT_3D_SIZE 2\n", &format!("{bad}\nLUT_3D_SIZE 2\n"));
        assert_eq!(parse_cube(&text), Err(CubeError::BadDomain), "{bad}");
    }
}

#[test]
fn cube_parser_rejects_a_missing_size() {
    assert_eq!(
        parse_cube("TITLE \"x\"\n0 0 0\n1 1 1\n"),
        Err(CubeError::MissingSize)
    );
    assert_eq!(parse_cube(""), Err(CubeError::MissingSize));
    // A size that is not a number, too small or too large is a bad size.
    for bad in [
        "LUT_3D_SIZE x",
        "LUT_3D_SIZE 1",
        "LUT_3D_SIZE 257",
        "LUT_3D_SIZE 0",
    ] {
        assert!(
            matches!(
                parse_cube(&format!("{bad}\n0 0 0\n")),
                Err(CubeError::BadSize(_))
            ),
            "{bad}"
        );
    }
    assert_eq!(parse_cube("LUT_1D_SIZE 4\n0 0 0\n"), Err(CubeError::Only1d));
    assert!(!CubeError::MissingSize.reason().is_empty());
}

#[test]
fn cube_parser_rejects_a_short_table() {
    let short = INVERT.replacen("0 0 0\n", "", 1);
    assert_eq!(parse_cube(&short), Err(CubeError::WrongRowCount(7, 8)));
    let long = format!("{INVERT}0 0 0\n");
    assert_eq!(parse_cube(&long), Err(CubeError::WrongRowCount(9, 8)));
    assert_eq!(
        parse_cube("LUT_3D_SIZE 2\n"),
        Err(CubeError::WrongRowCount(0, 8))
    );
    assert!(CubeError::WrongRowCount(7, 8).reason().contains('7'));
}

#[test]
fn cube_parser_rejects_a_non_numeric_row() {
    let bad = INVERT.replace("1 0 1\n", "1 zero 1\n");
    // The line number counts from 1, comments and the title included.
    assert_eq!(parse_cube(&bad), Err(CubeError::NotANumber(6)));
    // A row with two numbers, or a NaN, is not a row either.
    assert!(matches!(
        parse_cube(&INVERT.replace("1 0 1\n", "1 0\n")),
        Err(CubeError::NotANumber(_))
    ));
    assert!(matches!(
        parse_cube(&INVERT.replace("1 0 1\n", "1 NaN 1\n")),
        Err(CubeError::NotANumber(_))
    ));
}

/// Mid grey, 18% reflectance (full range, 0 to 1), from the unit tests of colour-science
/// (`colour/models/rgb/transfer_functions`). OpenColorIO has the same curves.
const GREY_CODE: [(Transform, f32); 4] = [
    (Transform::SLog3, 0.410_557),
    (Transform::LogC3, 0.391_007),
    (Transform::VLog, 0.423_311),
    (Transform::CLog3, 0.343_389),
];
/// Rec.709 encodes 18% grey at 0.4090.
const GREY_709: f32 = 0.409_0;

fn check_grey(t: Transform) {
    let code = GREY_CODE.iter().find(|(x, _)| *x == t).unwrap().1;
    assert!(
        (t.encode(0.18) - code).abs() < 1e-3,
        "{t:?} encode {}",
        t.encode(0.18)
    );
    assert!(
        (t.decode(code) - 0.18).abs() < 1e-3,
        "{t:?} decode {}",
        t.decode(code)
    );
    assert!(
        (t.apply(code) - GREY_709).abs() < 2e-3,
        "{t:?} apply {}",
        t.apply(code)
    );
    // Black stays dark, the top code stays in range, and the curve only rises.
    assert!(t.apply(0.0) <= 0.1, "{t:?}");
    assert!(t.apply(1.0) <= 1.0 && t.apply(1.0) > 0.95, "{t:?}");
    let mut last = -1.0;
    for i in 0..=200 {
        let v = t.apply(i as f32 / 200.0);
        assert!(v >= last - 1e-6, "{t:?} falls at {i}");
        last = v;
    }
    // The table matches the curve at a node on the grey axis.
    let c = t.cube(33);
    let n = 16; // 16 of 32 is code 0.5
    let row = c.table[n + 33 * n + 33 * 33 * n];
    let want = t.apply(0.5);
    assert!(
        row.iter().all(|v| (v - want).abs() < 2e-3),
        "{t:?} {row:?} {want}"
    );
}

#[test]
fn log_curves_match_the_values_of_colour_science() {
    // Reflectance and code value, from the tests and doctests of colour-science: canon.py
    // (CanonLog3 v1.2), sony.py (SLog3), arri.py (LogC3, EI 800) and panasonic_v_log.py (VLog).
    // V-Log at 0 and 90% is the 10-bit code of Panasonic's own table, so it has a wide limit.
    for (t, reflectance, code, limit) in [
        (Transform::CLog3, -0.1f32, -0.028_494_5f32, 1e-5f32),
        (Transform::CLog3, 0.0, 0.125_122_2, 1e-5),
        (Transform::CLog3, 0.18, 0.343_389_4, 1e-5),
        (Transform::CLog3, 1.0, 0.580_277_8, 1e-5),
        (Transform::SLog3, 0.0, 0.092_864_1, 1e-5),
        (Transform::SLog3, 0.18, 0.410_557_2, 1e-5),
        (Transform::SLog3, 1.0, 0.596_027_3, 1e-5),
        (Transform::LogC3, 0.0, 0.092_809, 1e-5),
        (Transform::LogC3, 0.18, 0.391_006_8, 1e-5),
        (Transform::LogC3, 1.0, 0.570_631_6, 1e-5),
        (Transform::VLog, 0.0, 128.0 / 1023.0, 0.5 / 1023.0),
        (Transform::VLog, 0.18, 0.423_311_4, 1e-5),
        (Transform::VLog, 0.9, 602.0 / 1023.0, 0.5 / 1023.0),
    ] {
        let got = t.encode(reflectance);
        assert!(
            (got - code).abs() <= limit,
            "{t:?} encode {reflectance}: {got}, not {code}"
        );
        // A code error of `limit` is at most 10 times that in light at these points.
        let back = t.decode(code);
        assert!(
            (back - reflectance).abs() <= 10.0 * limit,
            "{t:?} decode {code}: {back}, not {reflectance}"
        );
    }
}

#[test]
fn slog3_transform_matches_the_published_value_at_18_percent_grey() {
    check_grey(Transform::SLog3);
}

#[test]
fn logc3_transform_matches_the_published_value_at_18_percent_grey() {
    check_grey(Transform::LogC3);
}

#[test]
fn vlog_transform_matches_the_published_value_at_18_percent_grey() {
    check_grey(Transform::VLog);
}

#[test]
fn clog3_transform_matches_the_published_value_at_18_percent_grey() {
    check_grey(Transform::CLog3);
}

#[test]
fn transform_ids_round_trip() {
    for t in Transform::ALL {
        assert_eq!(Transform::from_id(t.id()), Some(t));
    }
    assert_eq!(Transform::from_id("nope"), None);
}

#[test]
fn bad_lut_keeps_the_old_one_and_shows_a_fault() {
    let mut s = LutState::default();
    assert!(s.active().is_none() && s.fault().is_none());
    s.load_file(Path::new("/luts/Invert.cube"), INVERT).unwrap();
    let old = s.active().cloned().unwrap();
    assert_eq!(old.name, "Invert.cube");
    assert_eq!(old.source, LutSource::File("/luts/Invert.cube".into()));
    // A bad file: the old LUT stays and the fault names the reason.
    let err = s
        .load_file(Path::new("/luts/Bad.cube"), "LUT_3D_SIZE 2\n0 0 0\n")
        .unwrap_err();
    assert_eq!(s.active(), Some(&old));
    assert_eq!(s.fault(), Some(err.reason().as_str()));
    // A file that cannot be read is the same.
    s.fail("Cannot read the file.".into());
    assert_eq!(s.active(), Some(&old));
    assert_eq!(s.fault(), Some("Cannot read the file."));
    // A good load clears the fault. A built-in replaces the file. CLEAR leaves none.
    s.load_file(Path::new("/luts/Other.cube"), INVERT).unwrap();
    assert!(s.fault().is_none());
    s.select(Transform::VLog);
    assert_eq!(
        s.active().unwrap().source,
        LutSource::Builtin(Transform::VLog)
    );
    s.fail("x".into());
    s.clear();
    assert!(s.active().is_none() && s.fault().is_none());
}

#[test]
fn transforms_decode_what_they_encode() {
    // Across the toe, the join of each curve and the highlights.
    for t in Transform::ALL {
        for x in [
            -0.01f32, 0.0, 0.005, 0.01, 0.011, 0.014, 0.02, 0.18, 0.5, 1.0, 4.0, 8.0,
        ] {
            if x < 0.0 && t != Transform::CLog3 {
                continue;
            }
            let back = t.decode(t.encode(x));
            assert!(
                (back - x).abs() < 2e-3 * x.abs().max(1.0),
                "{t:?} {x} -> {back}"
            );
        }
    }
}

#[test]
fn dark_values_use_the_linear_part_of_rec709() {
    // BT.709: below 0.018 the code value is 4.5 times the light.
    for t in [
        Transform::SLog3,
        Transform::LogC3,
        Transform::VLog,
        Transform::CLog3,
    ] {
        let out = t.apply(t.encode(0.01));
        assert!((out - 0.045).abs() < 1e-3, "{t:?} {out}");
    }
}

#[test]
fn built_in_cube_keeps_the_channels_apart() {
    let t = Transform::SLog3;
    let c = t.cube(3);
    let (dark, half) = (t.apply(0.0), t.apply(0.5));
    // Red changes fastest, then green, then blue.
    assert_eq!(c.table[1], [half, dark, dark]);
    assert_eq!(c.table[3], [dark, half, dark]);
    assert_eq!(c.table[9], [dark, dark, half]);
}
