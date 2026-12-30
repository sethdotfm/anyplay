mod common;

use anyplay_ui::model::*;
use anyplay_ui::panels::source_panel::{self, Picker};
use anyplay_ui::panels::{timeline, top_bar};
use anyplay_ui::widgets::button::Button;
use anyplay_ui::widgets::menu::{self, Item, Menu};
use anyplay_ui::widgets::{Elide, elide};
use anyplay_ui::{fonts, labels, testing, theme};
use common::*;
use egui::{Event, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, Rect, Shape, TouchPhase};
use egui::{pos2, vec2};
use egui_kittest::{Harness, kittest::Queryable};

const ELLIPSIS: char = '\u{2026}';

struct State {
    anchor: Rect,
    items: Vec<String>,
    selected: Option<usize>,
    chosen: Vec<usize>,
    dismissed: bool,
    rect: Rect,
}

fn names(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("Item {i}")).collect()
}

fn window(size: [f32; 2]) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))
}

fn menu_harness<'a>(
    size: [f32; 2],
    anchor: Rect,
    items: Vec<String>,
    selected: Option<usize>,
) -> Harness<'a, State> {
    Harness::builder()
        .with_size(size)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, s| {
                let items: Vec<Item> = s.items.iter().map(|l| Item::new(l)).collect();
                let out = Menu::new(ui.scope_id().with("test_menu"), s.anchor)
                    .items(items)
                    .selected(s.selected)
                    .show(ui);
                s.rect = out.rect;
                s.chosen.extend(out.chosen);
                s.dismissed |= out.dismissed;
            },
            State {
                anchor,
                items,
                selected,
                chosen: Vec::new(),
                dismissed: false,
                rect: Rect::NOTHING,
            },
        )
}

/// Painted handle rects of the menu scroll bar: the handle color, scroll bar wide.
fn scroll_handles<S>(h: &Harness<S>) -> Vec<Rect> {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Rect(r)
                if (r.fill == theme::EDGE || r.fill == theme::TEXT_MUTED)
                    && (r.rect.width() - theme::scroll_style().bar_width).abs() < 0.5 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect()
}

fn painted_rect<S>(h: &Harness<S>, text: &str) -> Option<Rect> {
    text_rects(h)
        .into_iter()
        .find(|(t, _)| t == text)
        .map(|(_, r)| r)
}

fn wheel(h: &mut Harness<State>, at: Pos2, dy: f32) {
    h.hover_at(at);
    h.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, dy),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    h.run();
}

fn press_at<S>(h: &mut Harness<S>, p: Pos2) {
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run();
    h.drop_at(p);
    h.run();
}

const SMALL: [f32; 2] = [800.0, 600.0];

fn top_anchor() -> Rect {
    Rect::from_min_size(pos2(100.0, 60.0), vec2(200.0, theme::BUTTON_HEIGHT))
}

#[test]
fn menu_with_40_items_fits_window_and_scrolls() {
    let mut h = menu_harness(SMALL, top_anchor(), names(40), None);
    h.run();
    let menu = h.state().rect;
    let inside = window(SMALL).shrink(theme::MENU_EDGE_MARGIN);
    assert!(inside.contains_rect(menu), "{menu:?} runs past {inside:?}");
    assert!(menu.top() >= top_anchor().bottom(), "opens below: {menu:?}");
    assert!(menu.width() >= top_anchor().width());
    let handles = scroll_handles(&h);
    assert_eq!(handles.len(), 1, "one visible scroll bar handle");
    assert!(menu.contains_rect(handles[0]));
    // The first rows are on screen, the last is not drawn inside the menu yet.
    assert!(menu.contains_rect(painted_rect(&h, "Item 1").unwrap()));
    assert!(
        painted_rect(&h, "Item 40").is_none_or(|r| !menu.contains_rect(r)),
        "all 40 rows fit, so the test shows nothing"
    );
}

#[test]
fn menu_few_items_has_no_scroll_bar() {
    let mut h = menu_harness(SMALL, top_anchor(), names(3), None);
    h.run();
    assert!(scroll_handles(&h).is_empty());
    let menu = h.state().rect;
    for name in names(3) {
        assert!(
            menu.contains_rect(painted_rect(&h, &name).unwrap()),
            "{name}"
        );
    }
}

#[test]
fn menu_last_item_reachable_by_scroll() {
    let mut h = menu_harness(SMALL, top_anchor(), names(40), None);
    h.run();
    let menu = h.state().rect;
    for _ in 0..40 {
        wheel(&mut h, menu.center(), -200.0);
    }
    let last = painted_rect(&h, "Item 40").expect("last row is drawn");
    assert!(menu.contains_rect(last), "{last:?} outside {menu:?}");
    press_at(&mut h, last.center());
    assert_eq!(h.state().chosen, [39]);
    assert!(!h.state().dismissed);
}

#[test]
fn menu_opens_above_when_no_room_below() {
    let anchor = Rect::from_min_size(pos2(100.0, 480.0), vec2(200.0, theme::BUTTON_HEIGHT));
    let mut h = menu_harness(SMALL, anchor, names(6), None);
    h.run();
    let menu = h.state().rect;
    assert!(menu.bottom() <= anchor.top(), "{menu:?} covers {anchor:?}");
    assert!(menu.top() >= theme::MENU_EDGE_MARGIN);
    for name in names(6) {
        assert!(
            menu.contains_rect(painted_rect(&h, &name).unwrap()),
            "{name}"
        );
    }

    // A long list above a low anchor uses the room above and scrolls.
    let mut h = menu_harness(SMALL, anchor, names(40), None);
    h.run();
    let menu = h.state().rect;
    assert!(menu.bottom() <= anchor.top());
    assert!(menu.top() >= theme::MENU_EDGE_MARGIN);
    assert_eq!(scroll_handles(&h).len(), 1);
}

#[test]
fn menu_place_picks_the_side_with_more_room() {
    let w = window(SMALL);
    let content = vec2(200.0, 1000.0);
    let high = Rect::from_min_size(pos2(10.0, 100.0), vec2(200.0, 48.0));
    let low = Rect::from_min_size(pos2(10.0, 450.0), vec2(200.0, 48.0));
    let below = menu::place(high, content, w);
    assert!(below.top() > high.bottom());
    assert_eq!(below.bottom(), w.bottom() - theme::MENU_EDGE_MARGIN);
    let above = menu::place(low, content, w);
    assert!(above.bottom() < low.top());
    assert_eq!(above.top(), w.top() + theme::MENU_EDGE_MARGIN);
    // Content that fits below goes below, even when there is more room above.
    let small = menu::place(low, vec2(200.0, 40.0), w);
    assert!(small.top() > low.bottom());
    assert_eq!(small.height(), 40.0);
}

#[test]
fn menu_shows_selected_item_on_open() {
    let mut h = menu_harness(SMALL, top_anchor(), names(40), Some(34));
    h.run();
    let menu = h.state().rect;
    let row = painted_rect(&h, "Item 35").expect("selected row is drawn");
    assert!(menu.contains_rect(row), "{row:?} outside {menu:?}");
    assert_eq!(text_color(&h, "Item 35"), Some(theme::TEXT_ON_LATCH));
    // After open the operator scrolls freely: the menu does not pull back to the selection.
    for _ in 0..40 {
        wheel(&mut h, menu.center(), 200.0);
    }
    assert!(menu.contains_rect(painted_rect(&h, "Item 1").unwrap()));
}

#[test]
fn menu_stays_inside_right_edge() {
    let anchor = Rect::from_min_size(pos2(690.0, 60.0), vec2(100.0, theme::BUTTON_HEIGHT));
    let long = "Microphone ".repeat(12);
    let mut h = menu_harness(SMALL, anchor, vec![long.clone(), "Short".into()], None);
    h.run();
    let menu = h.state().rect;
    assert!(
        menu.right() <= SMALL[0] - theme::MENU_EDGE_MARGIN,
        "{menu:?}"
    );
    assert!(menu.left() >= theme::MENU_EDGE_MARGIN);
    assert!(menu.width() <= theme::MENU_MAX_WIDTH);
    assert!(menu.width() >= anchor.width());
    for (t, r) in text_rects(&h) {
        assert!(menu.contains_rect(r), "{t:?} at {r:?} outside {menu:?}");
    }
    assert!(h.query_by_label(&long).is_some());
}

#[test]
fn menu_grows_while_open_and_rows_take_presses() {
    // A device list refresh adds rows while the menu is open.
    let anchor = Rect::from_min_size(pos2(100.0, 480.0), vec2(200.0, theme::BUTTON_HEIGHT));
    let mut h = menu_harness(SMALL, anchor, names(2), None);
    h.run();
    h.state_mut().items = names(6);
    h.run();
    let menu = h.state().rect;
    assert!(menu.bottom() <= anchor.top());
    let row = painted_rect(&h, "Item 6").expect("new row is drawn");
    assert!(menu.contains_rect(row), "{row:?} outside {menu:?}");
    press_at(&mut h, row.center());
    assert_eq!(h.state().chosen, [5]);
}

#[test]
fn menu_press_outside_dismisses() {
    let mut h = menu_harness(SMALL, top_anchor(), names(3), None);
    h.run();
    press_at(&mut h, pos2(700.0, 550.0));
    assert!(h.state().dismissed);
    assert!(h.state().chosen.is_empty());
}

struct Labels {
    long: String,
    hint: Option<&'static str>,
}

fn button_harness<'a>(long: &str, width: f32) -> Harness<'a, Labels> {
    Harness::builder()
        .with_size([480.0, 240.0])
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            move |ui, s| {
                let mut b = Button::new(&s.long).width(width);
                if let Some(hint) = s.hint {
                    b = b.key_hint(hint);
                }
                b.show(ui);
                Button::new(labels::OPEN).show(ui);
            },
            Labels {
                long: long.to_owned(),
                hint: None,
            },
        )
}

#[test]
fn button_grows_to_a_label_wider_than_its_width() {
    let long = "THIS LABEL IS MUCH TOO LONG FOR ITS BUTTON";
    let mut h = button_harness(long, 160.0);
    h.run();
    let rect = h.get_by_label(long).rect();
    assert!(rect.width() > 160.0, "{rect:?}");
    let drawn = text_rects(&h);
    let (_, text) = drawn.iter().find(|(t, _)| t == long).expect("drawn whole");
    assert!(rect.contains_rect(*text), "{text:?} outside {rect:?}");
    assert!(texts(&h).contains(&labels::OPEN.to_string()));
}

#[test]
fn button_key_hint_shows_on_hover() {
    let mut h = button_harness(labels::CLOSE, 160.0);
    h.state_mut().hint = Some("Home");
    h.run();
    let rect = h.get_by_label(labels::CLOSE).rect();
    h.hover_at(rect.center());
    h.run();
    assert!(texts(&h).contains(&"Home".to_string()), "{:?}", texts(&h));

    // A label that fits gets no hover text of its own.
    let mut h = button_harness(labels::CLOSE, 160.0);
    h.run();
    let rect = h.get_by_label(labels::CLOSE).rect();
    h.hover_at(rect.center());
    h.run();
    let count = texts(&h).iter().filter(|t| *t == labels::CLOSE).count();
    assert_eq!(count, 1, "a label that fits has a hover text");
}

const DEVICE: &str = "USB Audio Interface With A Very Long Product Name, Channels 3-4";

fn assert_middle_cut(text: &str) {
    assert!(text.contains(ELLIPSIS), "not cut: {text:?}");
    assert!(!text.ends_with(ELLIPSIS), "cut at the end: {text:?}");
    assert!(text.starts_with("USB"), "{text:?}");
    assert!(
        text.ends_with("3-4"),
        "the distinguishing end is lost: {text:?}"
    );
}

#[test]
fn device_value_wraps_and_the_menu_row_is_whole() {
    // The shared helper.
    let ctx = egui::Context::default();
    fonts::install(&ctx);
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let g = elide(ui, DEVICE, &theme::BODY, theme::TEXT, 200.0, Elide::Middle);
        assert!(g.size().x <= 200.0);
        assert_middle_cut(g.text());
        let g = elide(ui, DEVICE, &theme::BODY, theme::TEXT, 200.0, Elide::None);
        assert_eq!(g.text(), DEVICE, "no elide means no cut");
        let g = elide(ui, "Short", &theme::BODY, theme::TEXT, 200.0, Elide::Middle);
        assert_eq!(g.text(), "Short");
    });

    // Nothing draws this output; the font atlas upload is dropped on purpose.
    out.textures_delta.clear();

    // The AUDIO IN value of the live bar.
    let mut vm = testing::live();
    let choice = anyplay_ui::source::AudioChoice {
        id: "usb".into(),
        name: DEVICE.into(),
    };
    vm.sources.in_use.as_mut().unwrap().audio = Some(choice.clone());
    vm.sources.list[0].audio = vec![choice];
    let mut h = band(vm.clone());
    h.run();
    let field = h.get_by_label(labels::AUDIO_IN).rect();
    let (_, value) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == DEVICE)
        .expect("the selector shows the whole name");
    assert!(field.contains_rect(value), "{value:?} outside {field:?}");
    assert!(!texts(&h).iter().any(|t| t.contains(ELLIPSIS)));

    // Its row in the list of the CAMERA panel.
    let mut h = panel(vm);
    h.get_by_label(labels::AUDIO_IN).click();
    h.run();
    let item = h.get_by_label(DEVICE).rect();
    let cut: Vec<_> = text_rects(&h)
        .into_iter()
        .filter(|(t, r)| t.starts_with("USB") && item.contains_rect(*r))
        .collect();
    // The menu row shows the whole name.
    assert_eq!(cut.len(), 1, "{cut:?}");
    assert_eq!(cut[0].0, DEVICE);

    // The AUDIO OUTPUT value in the settings panel wraps, so the whole name shows.
    let mut vm = settings_model(2);
    vm.settings.audio_output.options[1] = DEVICE.into();
    vm.settings.audio_output.selected = Some(1);
    let mut h = bar(vm);
    h.run();
    h.get_by_label(labels::SETTINGS).click();
    h.run();
    h.run();
    let button = h.get_by_label(DEVICE).rect();
    assert!(
        !texts(&h).iter().any(|t| t.contains(ELLIPSIS)),
        "{:?}",
        texts(&h)
    );
    assert!(button.height() > theme::CONTROL_H, "{button:?}");
}

const BIG: [f32; 2] = [1440.0, 900.0];

fn band<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    harness(vm, BIG, |r| r.timeline, timeline::show)
}

/// The CAMERA panel over the band.
fn panel<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    let mut h = harness(vm, BIG, |r| r.timeline, source_panel::show);
    h.state_mut().view.source.show_at(Picker::Device);
    h.run();
    h.run();
    h
}

fn bar<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    harness(vm, BIG, |r| r.top_bar, top_bar::show)
}

fn settings_model(n: usize) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.settings.audio_output = Selector {
        options: (1..=n).map(|i| format!("Output {i}")).collect(),
        selected: Some(0),
    };
    vm
}

/// Exactly one menu was drawn in the last pass, inside the window, and it scrolls.
fn assert_one_scrolling_menu<S>(h: &Harness<S>, size: [f32; 2]) -> Rect {
    let shown = menu::shown(&h.ctx);
    assert_eq!(shown.len(), 1, "{shown:?}");
    let rect = shown[0];
    assert!(
        window(size)
            .shrink(theme::MENU_EDGE_MARGIN)
            .contains_rect(rect),
        "{rect:?}"
    );
    let handles = scroll_handles(h);
    assert_eq!(handles.len(), 1);
    assert!(rect.contains_rect(handles[0]));
    rect
}

#[test]
fn camera_panel_lists_use_menu_widget() {
    use anyplay_ui::source::{Formats, Source, SourceKind, Sources};
    let mut vm = testing::live();
    let list = (1..=40)
        .map(|i| Source {
            id: format!("d{i}"),
            kind: SourceKind::Camera,
            name: format!("Device {i}"),
            formats: Formats::Modes(Vec::new()),
            audio: Vec::new(),
            last_mode: None,
            default_audio: None,
            missing_audio: None,
            busy: false,
            playable: true,
        })
        .collect();
    vm.sources = Sources {
        list,
        ..Sources::default()
    };
    let mut h = panel(vm);
    assert!(menu::shown(&h.ctx).is_empty());
    h.get_by_label(labels::DEVICE).click();
    h.run();
    assert_one_scrolling_menu(&h, BIG);
}

#[test]
fn settings_audio_list_uses_menu_widget() {
    // The AUDIO OUTPUT list of the settings panel.
    let mut h = bar(settings_model(40));
    h.run();
    h.get_by_label(labels::SETTINGS).click();
    h.run();
    h.run();
    assert!(menu::shown(&h.ctx).is_empty());
    let select = h.get_by_label("Output 1").rect();
    press_at(&mut h, select.center());
    let rect = assert_one_scrolling_menu(&h, BIG);
    assert!(rect.width() >= select.width());
    let row = painted_rect(&h, "Output 2").unwrap();
    press_at(&mut h, row.center());
    use anyplay_ui::action::{Action, Setting};
    assert_eq!(
        h.state().actions,
        [
            Action::RefreshAudioOutputs,
            Action::SetSetting(Setting::AudioOutput(1))
        ]
    );
}

#[test]
fn open_menu_uses_menu_widget() {
    let mut h = harness(testing::normal_file(), BIG, |r| r.top_bar, top_bar::show);
    h.run();
    assert!(menu::shown(&h.ctx).is_empty());
    h.get_by_label(labels::OPEN).click();
    h.run();
    let shown = menu::shown(&h.ctx);
    assert_eq!(shown.len(), 1, "{shown:?}");
    let open = h.get_by_label(labels::OPEN).rect();
    assert!(shown[0].width() >= open.width());
    assert!(shown[0].top() >= open.bottom());
    for item in [labels::OPEN_FILE, labels::OPEN_CAMERA] {
        assert!(
            shown[0].contains_rect(h.get_by_label(item).rect()),
            "{item}"
        );
    }
}

#[test]
fn overlays_have_rim_and_10_px_radius() {
    let mut h = menu_harness(SMALL, top_anchor(), names(3), None);
    h.run();
    let menu = h.state().rect;
    let frame = shapes(&h)
        .into_iter()
        .find_map(|s| match s {
            Shape::Rect(r) if r.rect == menu && r.stroke.width > 0.0 => Some(r.clone()),
            _ => None,
        })
        .expect("no menu frame");
    assert_eq!(
        (frame.stroke.color, frame.stroke.width),
        (theme::SHADOW_RIM, 1.0)
    );
    assert_eq!(frame.corner_radius, egui::CornerRadius::same(10));
    assert_eq!(frame.fill, theme::SURFACE_OVERLAY);
}
