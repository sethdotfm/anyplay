//! SETTINGS scrolls inside the window, keeps the plugin links in the help text, and fits at the
//! four display scales (ticket 144).

mod common;

use anyplay_ui::model::*;
use anyplay_ui::panels::top_bar;
use anyplay_ui::shell::{Cx, Regions, ViewState, child_ui};
use anyplay_ui::{fonts, labels, testing, theme};
use common::*;
use egui::{Rect, Shape, vec2};
use egui_kittest::{Harness, kittest::Queryable};

const MIN_WINDOW: [f32; 2] = [1280.0, 720.0];
const SCALES: [f32; 4] = [1.0, 1.25, 1.5, 2.0];

/// Every row that can show: CUSTOM target, the DeckLink output row and the build line.
fn full_model() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.settings.loudness_target = LoudnessTargetKind::Custom;
    vm.settings.decklink = Decklink {
        state: PluginState::Installed {
            version: "1.0.0".into(),
        },
        driver_missing: true,
    };
    vm.settings.ndi = Ndi {
        state: PluginState::NotInstalled,
        runtime_missing: true,
        by_hand: false,
    };
    vm.top_bar.version = "0.2.0".into();
    vm.top_bar.build = Some(Build {
        commit: "a1b2c3d".into(),
        date: "2026-12-17".into(),
    });
    vm
}

fn open<'a>(vm: ViewModel, size: [f32; 2], scale: f32) -> Harness<'a, Panel> {
    let mut h = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(scale)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, panel: &mut Panel| {
                let rect = Regions::of(ui.ctx().content_rect()).top_bar;
                let mut out = Vec::new();
                {
                    let mut cx = Cx::new(&panel.vm, &mut panel.view, &mut out);
                    let mut child = child_ui(ui, rect, true);
                    top_bar::show(&mut child, &mut cx, rect);
                }
                panel.actions.extend(out);
            },
            Panel {
                vm,
                view: ViewState::default(),
                actions: Vec::new(),
            },
        );
    h.run();
    h.get_by_label(labels::SETTINGS).click();
    h.run();
    h.run();
    h
}

/// The panel frame: the biggest rectangle in the overlay fill.
fn panel_rect(h: &Harness<'_, Panel>) -> Rect {
    shapes(h)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Rect(r) if r.fill == theme::now().surface_overlay => Some(r.rect),
            _ => None,
        })
        .max_by(|a, b| a.area().total_cmp(&b.area()))
        .expect("the panel is painted")
}

fn build_line(h: &Harness<'_, Panel>) -> Rect {
    text_rects(h)
        .into_iter()
        .find(|(t, _)| t.contains("a1b2c3d"))
        .map(|(_, r)| r)
        .unwrap_or_else(|| panic!("build line not painted: {:?}", texts(h)))
}

fn scroll_to_end(h: &mut Harness<'_, Panel>) {
    let panel = panel_rect(h);
    h.hover_at(panel.center());
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -20_000.0),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run_steps(20);
}

#[test]
fn settings_panel_scrolls_to_last_row() {
    let mut h = open(full_model(), MIN_WINDOW, 1.0);
    let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(MIN_WINDOW[0], MIN_WINDOW[1]));
    let panel = panel_rect(&h);
    assert!(window.contains_rect(panel), "{panel:?} leaves {window:?}");
    // The rows do not all fit: the build line starts below the panel.
    assert!(build_line(&h).top() >= panel.bottom() - theme::SPACE_4);

    scroll_to_end(&mut h);
    let last = build_line(&h);
    let panel = panel_rect(&h);
    assert!(
        panel.contains_rect(last) && window.contains_rect(last),
        "scroll did not bring {last:?} into {panel:?}"
    );
}

#[test]
fn settings_plugin_links_are_inline_text() {
    // Tall enough that every row shows with no scroll, the CAPTIONS group included.
    let mut h = open(full_model(), [1440.0, 2400.0], 1.0);
    for (head, link, url) in [
        (
            labels::DECKLINK_HELP_HEAD,
            labels::DECKLINK_LINK,
            labels::BLACKMAGIC_DOWNLOAD_URL,
        ),
        (
            labels::NDI_HELP_HEAD,
            labels::NDI_LINK,
            labels::NDI_DOWNLOAD_URL,
        ),
    ] {
        let rect = h.get_by_label(link).rect();
        // Body text, not a button: one text line tall and far narrower than the control column.
        assert!(rect.height() < theme::CONTROL_H, "{link}: {rect:?}");
        assert!(
            rect.width() < theme::SETTINGS_CONTROL_WIDTH,
            "{link}: {rect:?}"
        );
        let line = [
            labels::plugin_help_head(head).as_str(),
            link,
            labels::plugin_help_tail().as_str(),
        ]
        .concat();
        let size = shapes(&h)
            .into_iter()
            .find_map(|s| match s {
                Shape::Text(t) if t.galley.text() == line => {
                    let section = &t.galley.job.sections[1];
                    Some(section.format.font_id.size)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{line:?} not painted"));
        assert_eq!(size, theme::BODY.size);
        // The link sits inside the help text, on its last line, with the tail after it.
        let help = text_rects(&h)
            .into_iter()
            .find(|(t, _)| *t == line)
            .unwrap_or_else(|| panic!("{line:?} not painted: {:?}", texts(&h)))
            .1;
        assert!(
            help.contains_rect(rect.shrink(0.5)),
            "{rect:?} not in {help:?}"
        );
        assert!(
            help.bottom() - rect.bottom() < theme::SPACE_3,
            "{rect:?} {help:?}"
        );
        assert!(rect.right() < help.right() + 1.0);
        // A press opens the page in the browser.
        let at = rect.center();
        h.hover_at(at);
        h.run();
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.step();
        }
        let opened: Vec<String> = h
            .output()
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(opened, [url.to_owned()], "{link}");
    }
}

#[test]
fn settings_panel_fits_at_four_scales() {
    for scale in SCALES {
        let mut h = open(full_model(), MIN_WINDOW, scale);
        let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(MIN_WINDOW[0], MIN_WINDOW[1]));
        let panel = panel_rect(&h);
        assert!(
            window.contains_rect(panel),
            "scale {scale}: {panel:?} leaves {window:?}"
        );
        scroll_to_end(&mut h);
        let last = build_line(&h);
        let panel = panel_rect(&h);
        assert!(
            panel.contains_rect(last),
            "scale {scale}: last row {last:?} is not in {panel:?}"
        );
        for (text, r) in text_rects(&h) {
            assert!(
                r.right() <= panel.right() + 0.5,
                "scale {scale}: {text} runs out of the panel: {r:?}"
            );
        }
    }
}

#[test]
fn settings_controls_share_one_column_and_rows_one_height() {
    let h = open(full_model(), [1440.0, 1400.0], 1.0);
    let left = |label: &str| {
        text_rects(&h)
            .into_iter()
            .find(|(t, _)| t == label)
            .unwrap()
            .1
    };
    // The first control of each row starts at the same left edge.
    let lefts: Vec<f32> = [
        labels::LOAD,
        labels::CHECKERBOARD,
        labels::DIGITAL_PEAK,
        labels::SYSTEM,
    ]
    .map(|l| h.get_by_label(l).rect().left())
    .to_vec();
    for x in &lefts {
        assert!((x - lefts[0]).abs() < 1.0, "{lefts:?}");
    }
    // Plain rows are the same height: SETTINGS_ROW_MIN_HEIGHT.
    let tops: Vec<f32> = [
        labels::AUDIO_OUTPUT,
        labels::BALLISTICS,
        labels::LOUDNESS_TARGET,
    ]
    .map(|l| left(l).center().y)
    .to_vec();
    for w in tops.windows(2) {
        assert!(
            (w[1] - w[0] - theme::SETTINGS_ROW_MIN_HEIGHT).abs() < 1.0,
            "{tops:?}"
        );
    }
}

#[test]
fn settings_panel_scrolls_at_1280_by_720() {
    // The CAPTIONS group makes the panel taller still; every row stays reachable at the minimum window.
    let mut h = open(full_model(), MIN_WINDOW, 1.0);
    let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(MIN_WINDOW[0], MIN_WINDOW[1]));
    assert!(window.contains_rect(panel_rect(&h)));
    let row = |h: &Harness<'_, Panel>, label: &str| {
        text_rects(h)
            .into_iter()
            .find(|(t, _)| t == label)
            .map(|(_, r)| r)
            .unwrap_or_else(|| panic!("{label} not painted"))
    };
    assert!(row(&h, labels::OUTLINE).top() >= panel_rect(&h).bottom() - theme::SPACE_4);

    // A step at a time, each caption row comes fully into the panel.
    let mut seen = [false; 3];
    let wanted = [labels::CAPTIONS_NAME, labels::POSITION, labels::OUTLINE];
    for _ in 0..40 {
        let panel = panel_rect(&h);
        for (i, label) in wanted.iter().enumerate() {
            seen[i] |= panel.contains_rect(row(&h, label));
        }
        h.hover_at(panel.center());
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -60.0),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run_steps(4);
    }
    assert_eq!(seen, [true; 3], "{wanted:?}");
    scroll_to_end(&mut h);
    let panel = panel_rect(&h);
    assert!(panel.contains_rect(build_line(&h)));
    // The joined BOX controls stay inside the panel.
    for (text, r) in text_rects(&h) {
        if text == "75%" || text == labels::SIZE_XL {
            assert!(r.right() <= panel.right(), "{text} {r:?}");
        }
    }
}

#[test]
fn settings_text_never_overlaps_text_or_a_line() {
    let mut plain = full_model();
    plain.settings.decklink.state = PluginState::NotAvailable;
    plain.settings.ndi.state = PluginState::NotAvailable;
    for vm in [full_model(), plain] {
        let h = open(vm, [1440.0, 2400.0], 1.0);
        let panel = panel_rect(&h);
        let inside: Vec<(String, Rect)> = text_rects(&h)
            .into_iter()
            .filter(|(t, r)| !t.trim().is_empty() && panel.contains_rect(*r))
            .map(|(t, r)| (t, r.shrink(1.0)))
            .collect();
        assert!(inside.iter().any(|(t, _)| t == labels::PLUGINS));
        for (i, (a, ra)) in inside.iter().enumerate() {
            for (b, rb) in &inside[i + 1..] {
                assert!(!ra.intersects(*rb), "{a:?} {ra:?} over {b:?} {rb:?}");
            }
        }
        for s in shapes(&h) {
            if let Shape::LineSegment { points: [p, q], .. } = s
                && p.y == q.y
                && panel.contains(*p)
            {
                let line = Rect::from_two_pos(*p, *q);
                for (t, r) in &inside {
                    assert!(!line.intersects(*r), "a line at {} cuts {t:?} {r:?}", p.y);
                }
            }
        }
    }
}
