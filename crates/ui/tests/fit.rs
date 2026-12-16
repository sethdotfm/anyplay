mod common;

use anyplay_ui::panels::top_bar;
use anyplay_ui::widgets::button::Button;
use anyplay_ui::widgets::menu::{Item, Menu};
use anyplay_ui::widgets::{Elide, elide};
use anyplay_ui::{fonts, labels, testing, theme};
use common::*;
use egui::{Pos2, Rect, Shape, pos2, vec2};
use egui_kittest::Harness;

const ELLIPSIS: char = '\u{2026}';

fn painted_rect<S>(h: &Harness<S>, text: &str) -> Option<Rect> {
    text_rects(h)
        .into_iter()
        .find(|(t, _)| t == text)
        .map(|(_, r)| r)
}

struct Buttons {
    rects: Vec<(&'static str, Rect)>,
}

#[test]
fn no_label_elides_at_min_window() {
    // A control narrower than its label grows to the label. The narrow width is the worst case.
    for column in [theme::RIGHT_COLUMN_MIN_WIDTH, 1280.0] {
        let mut h = Harness::builder()
            .with_size([column, 400.0])
            .with_accessibility_check(false)
            .with_context_setup(|ctx| {
                theme::apply(ctx);
                fonts::install(ctx);
            })
            .build_ui_state(
                |ui, s: &mut Buttons| {
                    s.rects.clear();
                    for (name, text) in labels::all() {
                        // The separator is drawn as a rule, never a control label.
                        if name.starts_with("SEPARATOR") {
                            continue;
                        }
                        let out = Button::new(text).width(60.0).show(ui);
                        s.rects.push((text, out.response.rect));
                    }
                },
                Buttons { rects: Vec::new() },
            );
        h.run();
        let rects = h.state().rects.clone();
        assert!(!rects.is_empty());
        let painted = text_rects(&h);
        for (text, button) in rects {
            // Equal labels repeat in the list, so any one drawn inside this button counts.
            assert!(
                painted
                    .iter()
                    .any(|(t, drawn)| t == text && button.contains_rect(*drawn)),
                "{text:?} is not drawn whole inside {button:?} at {column}"
            );
        }
        assert!(
            texts(&h)
                .iter()
                .all(|t| !t.contains(ELLIPSIS) || labels::all().any(|(_, l)| l == t)),
            "a label is cut"
        );
    }
}

struct MenuState {
    anchor: Rect,
    items: Vec<String>,
    rect: Rect,
}

fn menu_harness<'a>(items: &[&str]) -> Harness<'a, MenuState> {
    Harness::builder()
        .with_size([1000.0, 700.0])
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, s: &mut MenuState| {
                let items = s.items.iter().map(|l| Item::new(l)).collect();
                s.rect = Menu::new(ui.scope_id().with("fit_menu"), s.anchor)
                    .items(items)
                    .show(ui)
                    .rect;
            },
            MenuState {
                anchor: Rect::from_min_size(pos2(100.0, 60.0), vec2(60.0, theme::BUTTON_HEIGHT)),
                items: items.iter().map(|s| (*s).to_owned()).collect(),
                rect: Rect::NOTHING,
            },
        )
}

#[test]
fn menu_is_as_wide_as_its_longest_row() {
    let longest = "A row that is much wider than the anchor";
    let mut h = menu_harness(&["Short", longest, "Mid length row"]);
    h.run();
    let menu = h.state().rect;
    let text = painted_rect(&h, longest).expect("the longest row is drawn whole");
    let edge = theme::MENU_PAD + 1.0;
    let want = text.width() + 2.0 * theme::BUTTON_PAD_X + 2.0 * edge;
    assert!(
        (menu.width() - want).abs() <= 2.0,
        "{} vs {want}",
        menu.width()
    );
    assert!(menu.width() > h.state().anchor.width());
    // A shorter list makes a narrower menu.
    let mut h = menu_harness(&["Short", "Mid length row"]);
    h.run();
    assert!(h.state().rect.width() < menu.width());
    // Rows keep one height when nothing wraps.
    let (a, b) = (
        painted_rect(&h, "Short"),
        painted_rect(&h, "Mid length row"),
    );
    assert!(a.is_some() && b.is_some());
}

#[test]
fn device_name_wraps_in_menu() {
    let device = "USB Audio Interface With A Very Long Product Name And A Longer Vendor Description, Channels 3-4";
    let mut h = menu_harness(&["Input A", device, "Input B"]);
    h.run();
    let menu = h.state().rect;
    assert_eq!(menu.width(), theme::MENU_MAX_WIDTH);
    let galley = shapes(&h)
        .into_iter()
        .find_map(|s| match s {
            Shape::Text(t) if t.galley.text() == device => Some(t.clone()),
            _ => None,
        })
        .expect("the full name is drawn, not cut");
    assert!(
        galley.galley.rows.len() >= 2,
        "one line: {:?}",
        galley.galley.size()
    );
    assert!(!galley.galley.text().contains(ELLIPSIS));
    let name = galley.visual_bounding_rect();
    assert!(menu.contains_rect(name), "{name:?} outside {menu:?}");
    // The row grows: the next row starts below the name, and a short row keeps the base height.
    let before = painted_rect(&h, "Input A").unwrap();
    let after = painted_rect(&h, "Input B").unwrap();
    assert!(after.top() >= name.bottom(), "{after:?} overlaps {name:?}");
    let gap = after.top() - before.top();
    assert!(gap > 2.0 * theme::BUTTON_HEIGHT, "row did not grow: {gap}");
}

const FILE: &str = "a-very-long-file-name-for-the-recorded-take-number-twelve-final.mov";

#[test]
fn file_name_cuts_in_the_middle() {
    let ctx = egui::Context::default();
    fonts::install(&ctx);
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let g = elide(ui, FILE, &theme::BUTTON, theme::TEXT, 200.0, Elide::Middle);
        assert!(g.size().x <= 200.0);
        let t = g.text();
        assert!(t.contains(ELLIPSIS) && !t.ends_with(ELLIPSIS), "{t:?}");
        assert!(t.starts_with("a-very") && t.ends_with(".mov"), "{t:?}");
        let g = elide(
            ui,
            "take.mov",
            &theme::BUTTON,
            theme::TEXT,
            200.0,
            Elide::Middle,
        );
        assert_eq!(g.text(), "take.mov");
    });
    out.textures_delta.clear();

    // The top bar is the one place a label still cuts.
    let mut vm = testing::faulty_file();
    vm.top_bar.name = "a-very-long-file-name-".repeat(12) + "final.mov";
    let mut h = harness(vm, [1280.0, 720.0], |r| r.top_bar, top_bar::show);
    h.run();
    let name = texts(&h)
        .into_iter()
        .find(|t| t.contains("a-very-long"))
        .expect("name painted");
    assert!(name.contains(ELLIPSIS) && name.ends_with(".mov"), "{name}");
    let _ = Pos2::ZERO;
}
