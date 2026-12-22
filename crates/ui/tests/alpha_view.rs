mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::{alpha_view, top_bar};
use anyplay_ui::shell::{Output, Regions, Shell};
use anyplay_ui::{fonts, labels, testing, theme};
use common::*;
use egui::{Key, Modifiers, Pos2, Rect, pos2, vec2};
use egui_kittest::{Harness, kittest::Queryable};

const SIZE: [f32; 2] = [1440.0, 900.0];

fn regions() -> Regions {
    Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1])))
}

fn model(alpha: bool, view: AlphaView) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.picture.alpha = alpha;
    vm.picture.alpha_view = view;
    vm
}

/// The top bar, where the switch is.
fn bar<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    harness(vm, SIZE, |r: &Regions| r.top_bar, top_bar::show)
}

/// The picture panel of the alpha view: the A key and the fullscreen notice.
fn keys<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    harness(vm, SIZE, |r: &Regions| r.picture, alpha_view::show)
}

fn press(h: &mut Harness<Panel>, p: Pos2) {
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
}

/// The switch words, left to right, with the rect that holds all three.
fn switch_words(h: &Harness<Panel>) -> (Vec<String>, Option<Rect>) {
    let mut found: Vec<_> = text_rects(h)
        .into_iter()
        .filter(|(t, _)| AlphaView::ALL.iter().any(|v| v.label() == t))
        .collect();
    found.sort_by(|a, b| a.1.center().x.total_cmp(&b.1.center().x));
    let span = found.iter().map(|(_, r)| *r).reduce(|a, b| a.union(b));
    (found.into_iter().map(|(t, _)| t).collect(), span)
}

fn center_of(h: &Harness<Panel>, text: &str) -> Pos2 {
    text_rects(h)
        .into_iter()
        .find(|(t, _)| t == text)
        .unwrap_or_else(|| panic!("{text}: {:?}", texts(h)))
        .1
        .center()
}

#[test]
fn alpha_view_switch_is_in_the_top_bar() {
    let mut h = bar(model(true, AlphaView::Fill));
    h.run();
    let (words, span) = switch_words(&h);
    assert_eq!(words, [labels::FILL, labels::KEY, labels::SPLIT]);
    let span = span.unwrap();
    let top = regions().top_bar;
    assert!(top.contains_rect(span), "{span:?} not in {top:?}");
    // At the right, before FULLSCREEN and SETTINGS.
    let fullscreen = h.get_by_label(labels::FULLSCREEN).rect();
    let settings = h.get_by_label(labels::SETTINGS).rect();
    assert!(span.right() < fullscreen.left(), "{span:?} {fullscreen:?}");
    assert!(fullscreen.right() < settings.left());
    let close = h.get_by_label(labels::CLOSE).rect();
    assert!(span.left() > close.right());
    // The name stops before the switch.
    let name = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == &testing::normal_file().top_bar.name)
        .unwrap()
        .1;
    assert!(name.right() < span.left());

    // The whole window: the switch is in the top bar and nowhere on the picture.
    let mut h = window(model(true, AlphaView::Fill), false);
    h.run_steps(2);
    for word in [labels::FILL, labels::KEY, labels::SPLIT] {
        let rects: Vec<Rect> = shell_text_rects(&h)
            .into_iter()
            .filter(|(t, _)| t == word)
            .map(|(_, r)| r)
            .collect();
        assert_eq!(rects.len(), 1, "{word}: {rects:?}");
        assert!(top.contains_rect(rects[0]), "{word} at {:?}", rects[0]);
        assert!(!regions().picture.intersects(rects[0]));
    }
}

#[test]
fn alpha_view_switch_hidden_without_alpha() {
    let mut h = bar(model(false, AlphaView::Fill));
    h.run();
    assert!(switch_words(&h).0.is_empty(), "{:?}", texts(&h));
    let mut h = keys(model(false, AlphaView::Fill));
    h.run();
    h.key_press(Key::A);
    h.run();
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);

    // A file that failed to open has no picture, so no switch and no key.
    let mut vm = model(true, AlphaView::Fill);
    vm.picture.error = Some((
        Fault::new(FaultKind::CannotPlayThisFile),
        "No decoder.".into(),
    ));
    let mut h = bar(vm.clone());
    h.run();
    assert!(switch_words(&h).0.is_empty());
    let mut h = keys(vm);
    h.run();
    h.key_press(Key::A);
    h.run();
    assert!(h.state().actions.is_empty());

    // Nothing open: no switch.
    let mut empty = testing::empty();
    empty.picture.alpha = true;
    let mut h = bar(empty);
    h.run();
    assert!(switch_words(&h).0.is_empty());

    // The settings sheet and the drop overlay hold the key, as before.
    let mut sheet = model(true, AlphaView::Fill);
    sheet.settings_open = true;
    let mut dropping = model(true, AlphaView::Fill);
    dropping.drop = Some(DropHover::default());
    for vm in [sheet, dropping] {
        let mut h = keys(vm);
        h.run();
        h.key_press(Key::A);
        h.run();
        assert!(h.state().actions.is_empty());
    }
}

#[test]
fn a_key_cycles_alpha_view() {
    assert_eq!(AlphaView::default(), AlphaView::Fill);
    assert_eq!(AlphaView::Fill.next(), AlphaView::Key);
    assert_eq!(AlphaView::Key.next(), AlphaView::Split);
    assert_eq!(AlphaView::Split.next(), AlphaView::Fill);
    assert_eq!(AlphaView::Split.label(), "SPLIT");
    // The A key goes round, in every view, and only without a modifier.
    for view in AlphaView::ALL {
        let mut h = keys(model(true, view));
        h.run();
        h.key_press(Key::A);
        h.run();
        assert_eq!(
            h.state().actions,
            [Action::SetAlphaView(view.next())],
            "key on {view:?}"
        );
        let mut h = keys(model(true, view));
        h.run();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.run();
        assert!(h.state().actions.is_empty(), "{view:?}");
    }
    // From anywhere: the whole window, with no focus on the switch, gives one action.
    let mut h = window(model(true, AlphaView::Key), false);
    h.run_steps(2);
    h.key_press(Key::A);
    h.run_steps(1);
    let alpha: Vec<_> = h
        .state()
        .actions
        .iter()
        .filter(|a| matches!(a, Action::SetAlphaView(_)))
        .cloned()
        .collect();
    assert_eq!(alpha, [Action::SetAlphaView(AlphaView::Split)]);
    // Out of fullscreen the top bar shows the view, so there is no notice.
    assert!(!shell_texts(&h).contains(&alpha_view::notice_text(AlphaView::Split)));
}

#[test]
fn alpha_switch_has_three_positions() {
    for view in AlphaView::ALL {
        let mut h = bar(model(true, view));
        h.run();
        // One switch with three positions, in the order FILL, KEY, SPLIT.
        assert_eq!(
            switch_words(&h).0,
            [labels::FILL, labels::KEY, labels::SPLIT],
            "{view:?}"
        );
        // The chosen position is latched, never accent. FILL is the normal one and stays grey.
        assert_eq!(
            text_color(&h, view.label()),
            Some(theme::TEXT_ON_LATCH),
            "{view:?} is the chosen position"
        );
        for other in AlphaView::ALL.into_iter().filter(|o| *o != view) {
            assert_eq!(
                text_color(&h, other.label()),
                Some(theme::TEXT),
                "{other:?}"
            );
        }
        drop(h);

        // A press on a position goes there. A press on the chosen position changes nothing.
        for target in AlphaView::ALL {
            let mut h = bar(model(true, view));
            h.run();
            let at = center_of(&h, target.label());
            press(&mut h, at);
            let want: Vec<Action> = if target == view {
                vec![]
            } else {
                vec![Action::SetAlphaView(target)]
            };
            assert_eq!(h.state().actions, want, "{view:?} to {target:?}");
        }
    }
}

struct App {
    shell: Shell,
    vm: ViewModel,
    actions: Vec<Action>,
}

/// The whole window, stepped a quarter second at a time so the band's timers do not hold `run`.
fn window<'a>(mut vm: ViewModel, fullscreen: bool) -> Harness<'a, App> {
    vm.fullscreen = fullscreen;
    Harness::builder()
        .with_size(SIZE)
        .with_step_dt(0.25)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, app: &mut App| {
                let out: Output = app.shell.show(ui, &app.vm);
                app.actions.extend(out.actions.iter().cloned());
            },
            App {
                shell: Shell::default(),
                vm,
                actions: Vec::new(),
            },
        )
}

fn shell_text_rects(h: &Harness<App>) -> Vec<(String, Rect)> {
    fn walk(s: &egui::Shape, out: &mut Vec<(String, Rect)>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            egui::Shape::Text(t) => {
                out.push((t.galley.text().to_string(), t.visual_bounding_rect()))
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for c in &h.output().shapes {
        walk(&c.shape, &mut out);
    }
    out
}

fn shell_texts(h: &Harness<App>) -> Vec<String> {
    shell_text_rects(h).into_iter().map(|(t, _)| t).collect()
}

#[test]
fn fullscreen_a_key_names_the_new_view() {
    let notice = alpha_view::notice_text(AlphaView::Key);
    assert_eq!(notice, "ALPHA VIEW: KEY");
    let mut h = window(model(true, AlphaView::Fill), true);
    h.run_steps(2);
    // No top bar, so no switch, and no notice before the key.
    assert!(!shell_texts(&h).iter().any(|t| t == labels::SPLIT));
    assert!(!shell_texts(&h).contains(&notice));

    h.key_press(Key::A);
    h.run_steps(1);
    assert!(
        h.state()
            .actions
            .contains(&Action::SetAlphaView(AlphaView::Key)),
        "{:?}",
        h.state().actions
    );
    let rect = shell_text_rects(&h)
        .into_iter()
        .find(|(t, _)| *t == notice)
        .unwrap_or_else(|| panic!("no notice in {:?}", shell_texts(&h)))
        .1;
    assert_eq!(
        shell_text_rects(&h)
            .iter()
            .filter(|(t, _)| *t == notice)
            .count(),
        1
    );
    // Above the transport band, inside the window.
    let band_top = SIZE[1] - theme::TRANSPORT_BAND_HEIGHT;
    assert!(rect.bottom() < band_top && rect.top() > 0.0, "{rect:?}");

    // The notice is short: it goes after two seconds.
    h.run_steps(10);
    assert!(!shell_texts(&h).contains(&notice), "{:?}", shell_texts(&h));

    // The next press names the next view. The app changes the model between presses.
    h.state_mut().vm.picture.alpha_view = AlphaView::Key;
    h.key_press(Key::A);
    h.run_steps(1);
    assert!(shell_texts(&h).contains(&alpha_view::notice_text(AlphaView::Split)));

    // A track without alpha: the key does nothing and no notice shows.
    let mut h = window(model(false, AlphaView::Fill), true);
    h.run_steps(2);
    h.key_press(Key::A);
    h.run_steps(1);
    assert!(
        !h.state()
            .actions
            .iter()
            .any(|a| matches!(a, Action::SetAlphaView(_)))
    );
    assert!(
        !shell_texts(&h)
            .iter()
            .any(|t| t.starts_with(labels::ALPHA_VIEW))
    );
}

#[test]
fn split_view_rects_letterbox_each_half() {
    let area = Rect::from_min_size(pos2(0.0, 56.0), vec2(960.0, 700.0));
    let wide = 16.0 / 9.0;
    let full = Rect::from_center_size(area.center(), vec2(960.0, 540.0));
    assert_eq!(alpha_view::video_rects(area, wide, AlphaView::Fill), [full]);
    assert_eq!(alpha_view::video_rects(area, wide, AlphaView::Key), [full]);

    // Each half is 480 wide, so a 16:9 picture is 480 x 270, centred in its half.
    let split = alpha_view::video_rects(area, wide, AlphaView::Split);
    let left = Rect::from_center_size(pos2(240.0, area.center().y), vec2(480.0, 270.0));
    let right = Rect::from_center_size(pos2(720.0, area.center().y), vec2(480.0, 270.0));
    assert_eq!(split, [left, right]);

    // A tall picture fills the height of each half and has bars at its sides.
    let tall = 9.0 / 16.0;
    let split = alpha_view::video_rects(area, tall, AlphaView::Split);
    assert_eq!(split.len(), 2);
    for (r, half_center) in split.iter().zip([240.0, 720.0]) {
        assert_eq!(r.height(), 700.0);
        assert!((r.width() - 700.0 * tall).abs() < 1e-3, "{r:?}");
        assert!((r.center().x - half_center).abs() < 1e-3, "{r:?}");
    }
    assert!(split[0].right() <= area.center().x && split[1].left() >= area.center().x);

    // An odd width splits with no gap and no overlap between the halves.
    let odd = Rect::from_min_size(pos2(10.0, 0.0), vec2(961.0, 100.0));
    let split = alpha_view::video_rects(odd, 1.0, AlphaView::Split);
    assert_eq!(split[0].size(), split[1].size());
    assert!(odd.contains_rect(split[0]) && odd.contains_rect(split[1]));

    // No aspect yet: each view fills its part of the area.
    assert_eq!(
        alpha_view::video_rects(area, 0.0, AlphaView::Split),
        [
            Rect::from_min_max(area.min, pos2(480.0, area.bottom())),
            Rect::from_min_max(pos2(480.0, area.top()), area.max),
        ]
    );
}

#[test]
fn split_equals_the_old_fill_plus_key() {
    // SPLIT is the old FILL + KEY: two equal halves, fill on the left, key on the right.
    let area = Rect::from_min_size(pos2(0.0, 56.0), vec2(960.0, 700.0));
    let rects = alpha_view::video_rects(area, 16.0 / 9.0, AlphaView::Split);
    let mid = area.center().x;
    let half = |l: f32, r: f32| {
        Rect::from_center_size(
            pos2((l + r) / 2.0, area.center().y),
            vec2(r - l, (r - l) * 9.0 / 16.0),
        )
    };
    assert_eq!(rects, [half(0.0, mid), half(mid, 960.0)]);
    // The fill half, then the key half: the same order as the old view.
    assert_eq!(AlphaView::ALL.len(), 3);
    assert_eq!(AlphaView::Split.label(), "SPLIT");
}

#[test]
fn alpha_switch_and_windowed_scope_overlay_do_not_overlap_at_minimum_width() {
    use anyplay_scopes::{Frame, Matrix, ScopeData, ScopeKind};
    use anyplay_ui::shell::{Corner, Floating, ViewState, window_scope_rect};
    // The app's minimum window.
    const MIN: [f32; 2] = [1280.0, 720.0];
    let rgb: Vec<u8> = (0..64 * 8 * 3).map(|i| (i % 251) as u8).collect();
    let f = Frame::new(64, 8, &rgb).unwrap();
    let kinds = [
        ScopeKind::Waveform,
        ScopeKind::Parade,
        ScopeKind::Vectorscope,
        ScopeKind::Histogram,
    ];
    let mut vm = model(true, AlphaView::Fill);
    vm.scopes.kinds = kinds.to_vec();
    vm.scopes.overlay = true;
    vm.scopes.data = [
        ScopeData::Waveform(anyplay_scopes::waveform_luma(&f, Matrix::Bt709, 64)),
        ScopeData::Parade(anyplay_scopes::waveform_parade(&f, 64)),
        ScopeData::Vectorscope(anyplay_scopes::vectorscope(&f, Matrix::Bt709)),
        ScopeData::Histogram(Box::new(anyplay_scopes::histogram(&f, Matrix::Bt709))),
    ]
    .into_iter()
    .map(std::sync::Arc::new)
    .collect();
    let regions = Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(MIN[0], MIN[1])));
    // In the top right corner, the nearest place to the switch, and as large as it goes.
    let view = ViewState {
        scope_float_window: Some(Floating {
            size: Some(regions.picture.size()),
            ..Floating::at(Corner::TopRight)
        }),
        ..ViewState::default()
    };
    let overlay = window_scope_rect(regions.picture, &view, kinds.len());
    let mut h = Harness::builder()
        .with_size(MIN)
        .with_step_dt(0.25)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, app: &mut App| {
                let out: Output = app.shell.show(ui, &app.vm);
                app.actions.extend(out.actions.iter().cloned());
            },
            App {
                shell: Shell { view },
                vm,
                actions: Vec::new(),
            },
        );
    h.run();
    let switch = shell_text_rects(&h)
        .into_iter()
        .filter(|(t, _)| AlphaView::ALL.iter().any(|v| v.label() == t))
        .map(|(_, r)| r)
        .reduce(|a, b| a.union(b))
        .expect("the ALPHA VIEW switch");
    assert!(regions.top_bar.contains_rect(switch), "{switch:?}");
    assert!(regions.picture.contains_rect(overlay), "{overlay:?}");
    assert!(!switch.intersects(overlay), "{switch:?} meets {overlay:?}");
    let hide = shell_text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::HIDE)
        .map(|(_, r)| r)
        .expect("the overlay is drawn");
    assert!(overlay.contains_rect(hide), "{hide:?} in {overlay:?}");
    // The overlay does not take a press meant for the switch.
    let key = shell_text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::KEY)
        .map(|(_, r)| r.center())
        .unwrap();
    h.hover_at(key);
    h.run();
    h.drag_at(key);
    h.run();
    h.drop_at(key);
    h.run();
    assert!(
        h.state()
            .actions
            .contains(&Action::SetAlphaView(AlphaView::Key)),
        "{:?}",
        h.state().actions
    );
}
