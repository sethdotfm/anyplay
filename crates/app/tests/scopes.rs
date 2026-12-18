//! The scopes in `app`: the frame the GL surface reads back, and the bins made from it.

use anyplay_app::app::{bin_scopes, scopes_view};
use anyplay_app::video::{ScopeFrame, rgb_from_gl_rgba, scope_size};
use anyplay_scopes::{Matrix, ScopeData, ScopeKind, SignalRange, TraceMode};
use anyplay_ui::model::ScopesView;

#[test]
fn scope_frame_is_at_most_480_by_270_with_the_picture_aspect() {
    assert_eq!(scope_size(3840, 2160), (480, 270));
    assert_eq!(scope_size(1920, 1080), (480, 270));
    // A 4:3 picture is limited by its height.
    assert_eq!(scope_size(1440, 1080), (360, 270));
    // A tall picture is limited by its height too.
    assert_eq!(scope_size(1080, 1920), (152, 270));
    // A small picture is not enlarged.
    assert_eq!(scope_size(320, 180), (320, 180));
    // A zero size from an empty viewport still gives a pixel.
    assert_eq!(scope_size(0, 0), (1, 1));
}

#[test]
fn gl_readback_drops_alpha_and_puts_the_top_row_first() {
    // GL gives the bottom row first: here the bottom row is red, the top row is blue.
    let buf = [
        255, 0, 0, 9, 255, 0, 0, 9, // bottom
        0, 0, 255, 9, 0, 0, 255, 9, // top
    ];
    let rgb = rgb_from_gl_rgba(&buf, 2, 2).unwrap();
    assert_eq!(rgb, [0, 0, 255, 0, 0, 255, 255, 0, 0, 255, 0, 0]);
    assert_eq!(rgb_from_gl_rgba(&buf[..15], 2, 2), None, "short buffer");
    assert_eq!(rgb_from_gl_rgba(&buf, 0, 2), None);
}

#[test]
fn scope_view_takes_matrix_and_range_from_the_probe_tags() {
    let state = ScopesView {
        kinds: vec![ScopeKind::Vectorscope],
        overlay: true,
        ..ScopesView::default()
    };
    let v = scopes_view(&state, Some("bt2020nc"), Some("pc"));
    assert_eq!(v.matrix, Matrix::Bt2020);
    assert_eq!(v.range, SignalRange::Full);
    assert_eq!(v.kinds, [ScopeKind::Vectorscope]);
    assert!(v.overlay);
    // No tags: BT.709 and limited, as the player assumes.
    let v = scopes_view(&state, None, None);
    assert_eq!(v.matrix, Matrix::Bt709);
    assert_eq!(v.range, SignalRange::Limited);
}

#[test]
fn a_read_frame_bins_into_the_chosen_scope() {
    // A horizontal gray ramp, 64 by 8.
    let (w, h) = (64, 8);
    let rgb: Vec<u8> = (0..h)
        .flat_map(|_| (0..w).flat_map(|x| [(x * 4) as u8; 3]))
        .collect();
    let frame = ScopeFrame {
        width: w,
        height: h,
        rgb,
    };
    match bin_scopes(
        &frame,
        &[ScopeKind::Waveform],
        TraceMode::Mono,
        Matrix::Bt709,
    )
    .pop()
    {
        Some(ScopeData::Waveform(wf)) => {
            // One column for each frame column; the ramp rises from left to right.
            assert_eq!(wf.count(0, 0), h as u32);
            assert_eq!(wf.count(w - 1, (w - 1) * 4), h as u32);
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        bin_scopes(
            &frame,
            &[ScopeKind::Histogram],
            TraceMode::Mono,
            Matrix::Bt709
        )
        .pop(),
        Some(ScopeData::Histogram(_))
    ));
    let bad = ScopeFrame {
        width: 4,
        height: 4,
        rgb: vec![0; 5],
    };
    assert!(bin_scopes(&bad, &[ScopeKind::Waveform], TraceMode::Mono, Matrix::Bt709).is_empty());
}

#[test]
fn scope_mode_is_not_saved() {
    use anyplay_app::live::Memory;
    use anyplay_app::settings::{Settings, Store};
    // Every session starts in MONO, and the view keeps the mode the operator picked.
    assert_eq!(ScopesView::default().mode, TraceMode::Mono);
    let state = ScopesView {
        mode: TraceMode::Color,
        ..ScopesView::default()
    };
    assert_eq!(scopes_view(&state, None, None).mode, TraceMode::Color);
    // The settings file has no field for it.
    let dir = std::env::temp_dir().join(format!("anyplay-scope-mode-{}", std::process::id()));
    let store = Store::new(dir.join("settings.json"));
    store
        .save(&Settings::default(), &Memory::default())
        .unwrap();
    let text = std::fs::read_to_string(store.path())
        .unwrap()
        .to_lowercase();
    let _ = std::fs::remove_dir_all(&dir);
    for word in ["scope", "trace", "mono"] {
        assert!(!text.contains(word), "{word} is saved: {text}");
    }
}

#[test]
fn color_waveform_bins_carry_the_pixel_color() {
    let frame = ScopeFrame {
        width: 1,
        height: 1,
        rgb: vec![200, 0, 0],
    };
    let Some(ScopeData::Waveform(c)) = bin_scopes(
        &frame,
        &[ScopeKind::Waveform],
        TraceMode::Color,
        Matrix::Bt709,
    )
    .pop() else {
        panic!("no waveform")
    };
    // BT.709 luma of (200, 0, 0) is 42.5, in bin 43.
    assert_eq!(c.mean_rgb(0, 43), Some([200, 0, 0]));
    let Some(ScopeData::Waveform(m)) = bin_scopes(
        &frame,
        &[ScopeKind::Waveform],
        TraceMode::Mono,
        Matrix::Bt709,
    )
    .pop() else {
        panic!("no waveform")
    };
    assert_eq!(m.mean_rgb(0, 43), None);
}

#[test]
fn one_read_frame_bins_every_scope_that_is_on() {
    let (w, h) = (16, 4);
    let rgb: Vec<u8> = (0..w * h).flat_map(|i| [(i * 4) as u8, 50, 200]).collect();
    let frame = ScopeFrame {
        width: w,
        height: h,
        rgb,
    };
    let all = bin_scopes(&frame, &ScopeKind::ALL, TraceMode::Color, Matrix::Bt709);
    assert_eq!(
        all.iter().map(ScopeData::kind).collect::<Vec<_>>(),
        ScopeKind::ALL
    );
    let two = bin_scopes(
        &frame,
        &[ScopeKind::Parade, ScopeKind::Vectorscope],
        TraceMode::Mono,
        Matrix::Bt709,
    );
    assert_eq!(
        two.iter().map(ScopeData::kind).collect::<Vec<_>>(),
        [ScopeKind::Parade, ScopeKind::Vectorscope]
    );
    assert!(bin_scopes(&frame, &[], TraceMode::Mono, Matrix::Bt709).is_empty());
}
