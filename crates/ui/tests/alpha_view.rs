mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::alpha_view;
use anyplay_ui::shell::Regions;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Key, Modifiers, Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;

const SIZE: [f32; 2] = [1440.0, 900.0];

fn picture() -> Rect {
    Regions::of(Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]))).picture
}

fn model(alpha: bool, view: AlphaView) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.picture.alpha = alpha;
    vm.picture.alpha_view = view;
    vm
}

fn panel<'a>(vm: ViewModel) -> Harness<'a, Panel> {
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

fn shown_in(h: &Harness<Panel>, r: Rect) -> Vec<String> {
    text_rects(h)
        .into_iter()
        .filter(|(_, tr)| r.contains_rect(*tr))
        .map(|(t, _)| t)
        .collect()
}

#[test]
fn alpha_view_control_hidden_without_alpha() {
    let control = alpha_view::control_rect(picture());
    // The control is a compact button at the top right of the picture, inside it.
    assert!(picture().contains_rect(control));
    assert_eq!(control.height(), theme::BUTTON_COMPACT_HEIGHT);
    assert_eq!(control.right(), picture().right() - theme::S3);
    assert_eq!(control.top(), picture().top() + theme::S3);

    let mut h = panel(model(false, AlphaView::Fill));
    h.run();
    assert!(texts(&h).is_empty(), "{:?}", texts(&h));
    press(&mut h, control.center());
    h.key_press(Key::A);
    h.run();
    assert!(h.state().actions.is_empty(), "{:?}", h.state().actions);

    // The same model with alpha shows the control and its current view.
    let mut h = panel(model(true, AlphaView::Fill));
    h.run();
    assert_eq!(shown_in(&h, control), [labels::FILL]);

    // A file that failed to open has no picture, so no control.
    let mut vm = model(true, AlphaView::Fill);
    vm.picture.error = Some((
        Fault::new(FaultKind::CannotPlayThisFile),
        "No decoder.".into(),
    ));
    let mut h = panel(vm);
    h.run();
    assert!(shown_in(&h, control).is_empty());

    // The settings sheet and the drop overlay cover the picture: the control and its key wait.
    let mut sheet = model(true, AlphaView::Fill);
    sheet.settings_open = true;
    let mut dropping = model(true, AlphaView::Fill);
    dropping.drop = Some(DropHover::default());
    for vm in [sheet, dropping] {
        let mut h = panel(vm);
        h.run();
        assert!(shown_in(&h, control).is_empty());
        h.key_press(Key::A);
        h.run();
        assert!(h.state().actions.is_empty());
    }
    // So does the open fault list, which hangs over the top right of the picture.
    let mut h = panel(model(true, AlphaView::Fill));
    h.state_mut().view.fault_list_open = true;
    h.run();
    assert!(shown_in(&h, control).is_empty());
}

#[test]
fn alpha_view_cycles_fill_key_split() {
    assert_eq!(AlphaView::default(), AlphaView::Fill);
    assert_eq!(AlphaView::Fill.next(), AlphaView::Key);
    assert_eq!(AlphaView::Key.next(), AlphaView::FillKey);
    assert_eq!(AlphaView::FillKey.next(), AlphaView::Fill);
    assert_eq!(AlphaView::FillKey.label(), "FILL + KEY");

    let control = alpha_view::control_rect(picture());
    for view in [AlphaView::Fill, AlphaView::Key, AlphaView::FillKey] {
        let mut h = panel(model(true, view));
        h.run();
        assert_eq!(shown_in(&h, control), [view.label()], "{view:?}");
        // FILL is the normal view and stays grey; KEY and FILL + KEY are a selection in cyan.
        let cyan = strokes_at(&h, control).contains(&theme::SELECT_CYAN);
        assert_eq!(cyan, view != AlphaView::Fill, "{view:?}");

        press(&mut h, control.center());
        assert_eq!(
            h.state().actions,
            [Action::SetAlphaView(view.next())],
            "press on {view:?}"
        );

        let mut h = panel(model(true, view));
        h.run();
        h.key_press(Key::A);
        h.run();
        assert_eq!(
            h.state().actions,
            [Action::SetAlphaView(view.next())],
            "key on {view:?}"
        );
        // Cmd+A or Ctrl+A is not the alpha view key.
        let mut h = panel(model(true, view));
        h.run();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.run();
        assert!(h.state().actions.is_empty(), "{view:?}");
    }
}

#[test]
fn split_view_rects_letterbox_each_half() {
    let area = Rect::from_min_size(pos2(0.0, 56.0), vec2(960.0, 700.0));
    let wide = 16.0 / 9.0;
    let full = Rect::from_center_size(area.center(), vec2(960.0, 540.0));
    assert_eq!(alpha_view::video_rects(area, wide, AlphaView::Fill), [full]);
    assert_eq!(alpha_view::video_rects(area, wide, AlphaView::Key), [full]);

    // Each half is 480 wide, so a 16:9 picture is 480 x 270, centred in its half.
    let split = alpha_view::video_rects(area, wide, AlphaView::FillKey);
    let left = Rect::from_center_size(pos2(240.0, area.center().y), vec2(480.0, 270.0));
    let right = Rect::from_center_size(pos2(720.0, area.center().y), vec2(480.0, 270.0));
    assert_eq!(split, [left, right]);

    // A tall picture fills the height of each half and has bars at its sides.
    let tall = 9.0 / 16.0;
    let split = alpha_view::video_rects(area, tall, AlphaView::FillKey);
    assert_eq!(split.len(), 2);
    for (r, half_center) in split.iter().zip([240.0, 720.0]) {
        assert_eq!(r.height(), 700.0);
        assert!((r.width() - 700.0 * tall).abs() < 1e-3, "{r:?}");
        assert!((r.center().x - half_center).abs() < 1e-3, "{r:?}");
    }
    assert!(split[0].right() <= area.center().x && split[1].left() >= area.center().x);

    // An odd width splits with no gap and no overlap between the halves.
    let odd = Rect::from_min_size(pos2(10.0, 0.0), vec2(961.0, 100.0));
    let split = alpha_view::video_rects(odd, 1.0, AlphaView::FillKey);
    assert_eq!(split[0].size(), split[1].size());
    assert!(odd.contains_rect(split[0]) && odd.contains_rect(split[1]));

    // No aspect yet: each view fills its part of the area.
    assert_eq!(
        alpha_view::video_rects(area, 0.0, AlphaView::FillKey),
        [
            Rect::from_min_max(area.min, pos2(480.0, area.bottom())),
            Rect::from_min_max(pos2(480.0, area.top()), area.max),
        ]
    );
}
