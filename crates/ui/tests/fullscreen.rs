use anyplay_scopes::Aids;
use anyplay_ui::action::Action;
use anyplay_ui::fonts;
use anyplay_ui::model::*;
use anyplay_ui::shell::{self, Output, Regions, Shell};
use anyplay_ui::{labels, testing, theme};
use egui::{Key, Modifiers, Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

struct App {
    shell: Shell,
    vm: ViewModel,
    last: Option<Output>,
    actions: Vec<Action>,
}

fn harness_stepped<'a>(vm: ViewModel, size: [f32; 2], step_dt: f32) -> Harness<'a, App> {
    Harness::builder()
        .with_size(size)
        .with_step_dt(step_dt)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, app: &mut App| {
                let out = app.shell.show(ui, &app.vm);
                app.actions.extend(out.actions.iter().cloned());
                app.last = Some(out);
            },
            App {
                shell: Shell::default(),
                vm,
                last: None,
                actions: Vec::new(),
            },
        )
}

const SIZE: [f32; 2] = [1920.0, 1080.0];

fn window() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]))
}

fn full() -> ViewModel {
    let mut vm = testing::normal_file();
    vm.fullscreen = true;
    vm
}

fn app<'a>(vm: ViewModel) -> Harness<'a, App> {
    let mut h = harness_stepped(vm, SIZE, 0.25);
    // Two frames (0.5 s): `run` would also wait out the band's 2 s repaint timer.
    h.run_steps(2);
    h
}

fn texts(h: &Harness<App>) -> Vec<String> {
    h.output()
        .shapes
        .iter()
        .flat_map(|c| {
            let mut out = Vec::new();
            fn walk(s: &egui::Shape, out: &mut Vec<String>) {
                match s {
                    egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                    egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                    _ => {}
                }
            }
            walk(&c.shape, &mut out);
            out
        })
        .collect()
}

fn shows(h: &Harness<App>, word: &str) -> bool {
    texts(h).iter().any(|t| t == word)
}

/// The play position text, which only the transport band draws.
fn band_shows(h: &Harness<App>) -> bool {
    texts(h).iter().any(|t| t.starts_with("01:00:12:05"))
}

fn overlay(h: &Harness<App>) -> Option<Rect> {
    h.state().last.as_ref().unwrap().overlay
}

fn actions(h: &Harness<App>) -> Vec<Action> {
    h.state().actions.clone()
}

fn press(h: &mut Harness<App>, p: Pos2) {
    h.hover_at(p);
    h.run();
    h.drag_at(p);
    h.run_steps(2);
    h.drop_at(p);
    // The fades run on the kittest clock, so a fixed count of frames settles them.
    h.run_steps(8);
}

#[test]
fn fullscreen_key_toggles_the_viewport() {
    // Windowed, each of the three keys asks for fullscreen.
    let combo = Modifiers {
        ctrl: true,
        mac_cmd: true,
        ..Modifiers::NONE
    };
    for (key, mods) in [
        (Key::F, Modifiers::NONE),
        (Key::F11, Modifiers::NONE),
        (Key::F, combo),
    ] {
        let mut h = app(testing::normal_file());
        h.key_press_modifiers(mods, key);
        h.run();
        assert_eq!(actions(&h), [Action::SetFullscreen(true)], "{key:?}");
        // In fullscreen the same key leaves it.
        let mut h = app(full());
        h.key_press_modifiers(mods, key);
        h.run();
        assert_eq!(actions(&h), [Action::SetFullscreen(false)], "{key:?}");
    }
    // Cmd+F or Ctrl+F alone is not the key, and an empty window has nothing to show fullscreen.
    let mut h = app(testing::normal_file());
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run();
    assert!(actions(&h).is_empty());
    let mut h = app(testing::empty());
    h.key_press(Key::F);
    h.run();
    assert!(actions(&h).is_empty());
}

#[test]
fn escape_leaves_fullscreen() {
    let mut h = app(full());
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(actions(&h), [Action::SetFullscreen(false)]);
    // In a window Escape does not ask for anything.
    let mut h = app(testing::normal_file());
    h.key_press(Key::Escape);
    h.run();
    assert!(!actions(&h).contains(&Action::SetFullscreen(false)));
}

#[test]
fn fullscreen_shows_picture_and_transport_only() {
    let h = app(full());
    let out = h.state().last.as_ref().unwrap();
    assert_eq!(out.picture_rect, window(), "the picture takes the window");
    assert!(out.regions.transport.bottom() == window().bottom());
    assert!(band_shows(&h), "{:?}", texts(&h));
    for word in [
        "sample.mov",
        labels::CODEC,
        labels::TAB_VIDEO,
        labels::TAB_COLOR,
        labels::OPEN,
        labels::SETTINGS,
    ] {
        assert!(!shows(&h, word), "{word}");
    }
    // The windowed layout is not drawn: its timeline band and sidebar are gone.
    let windowed = Regions::of(window());
    assert_ne!(out.regions.picture, windowed.picture);
}

#[test]
fn unpinned_band_hides_after_2_s() {
    let mut h = app(full());
    assert!(band_shows(&h));
    h.run_steps(1); // about 1 s in
    assert!(band_shows(&h), "still inside the 2 s");
    h.run_steps(12); // 3 s and more
    assert!(!band_shows(&h), "{:?}", texts(&h));
    // The picture stays, and so does the overlay.
    assert!(overlay(&h).is_some());
}

#[test]
fn pin_keeps_the_band_visible() {
    let mut h = app(full());
    let pin = shell::pin_rect(h.state().last.as_ref().unwrap().regions.transport);
    assert!(h.query_by_label(labels::PIN).is_some());
    press(&mut h, pin.center());
    h.run_steps(24); // 6 s with the pointer still
    assert!(band_shows(&h), "a pinned band stays");
    // A second press lets it go.
    press(&mut h, pin.center());
    h.run_steps(24);
    assert!(!band_shows(&h));
}

#[test]
fn band_shows_on_pointer_move() {
    let mut h = app(full());
    h.run_steps(16);
    assert!(!band_shows(&h));
    h.hover_at(pos2(600.0, 400.0));
    h.run();
    assert!(band_shows(&h), "a move shows the band");
    h.run_steps(16);
    assert!(!band_shows(&h), "and it hides again after 2 s");
}

#[test]
fn meter_overlay_defaults_top_left() {
    let h = app(full());
    let r = overlay(&h).expect("the overlay shows in fullscreen");
    let inset = theme::SPACE_5;
    assert_eq!(r.left_top(), pos2(inset, inset));
    assert!(window().contains_rect(r));
    // It is the meters: the mode row is in it.
    assert!(shows(&h, labels::MONITOR));
    // Windowed there is no overlay.
    let w = app(testing::normal_file());
    assert_eq!(overlay(&w), None);
}

#[test]
fn meter_overlay_snaps_to_the_nearest_corner() {
    let mut h = app(full());
    let r = overlay(&h).unwrap();
    let grab = shell::overlay_handle(r).center();
    // Drop it 20 px short of the bottom right corner, in both directions: it snaps into the corner.
    let area = shell::overlay_area(window());
    let corner = pos2(
        area.right() - theme::SPACE_5,
        area.bottom() - theme::SPACE_5,
    );
    let target = grab + (corner - vec2(20.0, 20.0) - r.right_bottom());
    h.hover_at(grab);
    h.run();
    h.drag_at(grab);
    h.run();
    h.hover_at(grab + (target - grab) * 0.5);
    h.run();
    h.hover_at(target);
    h.run();
    h.drop_at(target);
    h.run();
    let s = overlay(&h).unwrap();
    assert_eq!(s.right_bottom(), corner);
    // Far from every corner it stays where it was dropped.
    let mut h = app(full());
    let r = overlay(&h).unwrap();
    let grab = shell::overlay_handle(r).center();
    let target = grab + vec2(700.0, 300.0);
    h.hover_at(grab);
    h.run();
    h.drag_at(grab);
    h.run();
    h.hover_at(target);
    h.run();
    h.drop_at(target);
    h.run();
    let s = overlay(&h).unwrap();
    assert!((s.left() - (r.left() + 700.0)).abs() < 1.0, "{s:?}");
    assert!((s.top() - (r.top() + 300.0)).abs() < 1.0, "{s:?}");
}

#[test]
fn meter_overlay_hide_and_show() {
    let mut h = app(full());
    let r = overlay(&h).unwrap();
    press(&mut h, shell::overlay_hide(r).center());
    assert_eq!(overlay(&h), None);
    assert!(!shows(&h, labels::MONITOR));
    h.key_press(Key::M);
    h.run();
    assert!(overlay(&h).is_some());
    assert!(shows(&h, labels::MONITOR));
    // M hides it again.
    h.key_press(Key::M);
    h.run();
    assert_eq!(overlay(&h), None);
}

#[test]
fn overlay_has_no_tabs() {
    let h = app(full());
    for tab in [
        labels::TAB_VIDEO,
        labels::TAB_AUDIO,
        labels::TAB_COLOR,
        labels::TAB_METADATA,
        labels::FILE,
    ] {
        assert!(!shows(&h, tab), "{tab}");
    }
}

fn click(h: &mut Harness<App>, p: Pos2) {
    press(h, p);
}

#[test]
fn fullscreen_button_in_the_top_bar_enters_fullscreen() {
    let mut h = app(testing::normal_file());
    assert!(shows(&h, labels::SETTINGS));
    // The button is an icon, so find it by the accessible name.
    let r = h.get_by_label(labels::FULLSCREEN).rect();
    click(&mut h, r.center());
    assert_eq!(actions(&h), [Action::SetFullscreen(true)]);
    // It sits right of SETTINGS, and with nothing open it does nothing.
    let settings = h.get_by_label(labels::SETTINGS).rect();
    assert!(settings.right() < r.left());
    let mut h = app(testing::empty());
    let r = h.get_by_label(labels::FULLSCREEN).rect();
    click(&mut h, r.center());
    assert!(actions(&h).is_empty());
}

fn transport_rect(h: &Harness<App>) -> Rect {
    h.state().last.as_ref().unwrap().regions.transport
}

#[test]
fn fullscreen_band_button_leaves_fullscreen() {
    let mut h = app(full());
    let leave = shell::band_leave_rect(transport_rect(&h));
    click(&mut h, leave.center());
    assert_eq!(actions(&h), [Action::SetFullscreen(false)]);
}

#[test]
fn hidden_meters_show_again_from_a_band_button() {
    let mut h = app(full());
    let r = overlay(&h).unwrap();
    press(&mut h, shell::overlay_hide(r).center());
    assert_eq!(overlay(&h), None);
    // The band shows on a pointer move, and METERS brings the overlay back.
    h.hover_at(pos2(600.0, 400.0));
    h.run();
    assert!(shows(&h, labels::METER_OVERLAY));
    let meters = shell::band_meters_rect(transport_rect(&h));
    click(&mut h, meters.center());
    assert!(overlay(&h).is_some());
    assert!(shows(&h, labels::MONITOR));
    // A second press hides it again.
    click(&mut h, meters.center());
    assert_eq!(overlay(&h), None);
}

#[test]
fn band_auto_hide_fades_and_takes_no_input_when_hidden() {
    let mut h = harness_stepped(full(), SIZE, 0.01);
    h.run_steps(30);
    assert_eq!(shell::fullscreen_motion(&h.ctx).band, 1.0);
    // Run to the point where the 2 s are over and the band is on its way out.
    let mut saw_fade = false;
    for _ in 0..400 {
        h.step();
        let b = shell::fullscreen_motion(&h.ctx).band;
        if b > 0.0 && b < 1.0 {
            saw_fade = true;
            break;
        }
    }
    assert!(saw_fade, "the band fades instead of popping");
    h.run_steps(60);
    assert_eq!(shell::fullscreen_motion(&h.ctx).band, 0.0);
    assert!(!band_shows(&h));
    // Gone: no button of the band is left to take a press.
    for label in [
        labels::METER_OVERLAY,
        labels::SCOPE_OVERLAY,
        labels::PIN,
        labels::FULLSCREEN,
    ] {
        assert!(h.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn meter_overlay_snaps_into_the_corner_with_an_animation() {
    let mut h = harness_stepped(full(), SIZE, 0.01);
    h.run_steps(40);
    let r = overlay(&h).unwrap();
    let grab = shell::overlay_handle(r).center();
    let area = shell::overlay_area(window());
    let corner = shell::overlay_rect(
        area,
        shell::OverlayPos::Corner(shell::Corner::TopRight),
        full().audio.channels.len(),
    );
    // Let go 30 px short of the top right corner.
    let target = grab + (corner.min - r.min) - vec2(30.0, -10.0);
    h.hover_at(grab);
    h.run_steps(2);
    h.drag_at(grab);
    h.run_steps(2);
    h.hover_at(target);
    h.run_steps(2);
    // No lag: the panel is under the pointer in the frame of the move.
    let held = overlay(&h).unwrap();
    assert!(
        (held.min - (r.min + (target - grab))).length() < 1.0,
        "{held:?}"
    );
    h.drop_at(target);
    h.step();
    let first = overlay(&h).unwrap();
    assert_ne!(first.min, corner.min, "it has not jumped to the corner");
    assert!(first.min.distance(corner.min) < shell::OVERLAY_SNAP + 1.0);
    h.run_steps(30);
    assert_eq!(overlay(&h).unwrap().min, corner.min);
}

#[test]
fn meter_overlay_never_snaps_under_the_band() {
    let mut h = app(full());
    let band = transport_rect(&h);
    let r = overlay(&h).unwrap();
    let grab = shell::overlay_handle(r).center();
    // Drag it into the bottom right corner of the window, over the band.
    let target = pos2(window().right() - 60.0, window().bottom() - 10.0);
    h.hover_at(grab);
    h.run();
    h.drag_at(grab);
    h.run();
    h.hover_at(target);
    h.run();
    assert!(
        overlay(&h).unwrap().bottom() <= band.top(),
        "{:?}",
        overlay(&h)
    );
    h.drop_at(target);
    h.run();
    let s = overlay(&h).unwrap();
    // The inset stays between the overlay and the band, with nothing hanging over the band.
    assert!(s.bottom() <= band.top() - theme::SPACE_5, "{s:?}");
    // The geometry says the same for every corner and for a free spot.
    let area = shell::overlay_area(window());
    for pos in [
        shell::OverlayPos::Corner(shell::Corner::BottomLeft),
        shell::OverlayPos::Corner(shell::Corner::BottomRight),
        shell::OverlayPos::Free(pos2(500.0, 5000.0)),
    ] {
        assert!(shell::overlay_rect(area, pos, full().audio.channels.len()).bottom() <= band.top());
    }
}

#[test]
fn fullscreen_enter_and_leave_animate_with_the_motion_tokens() {
    let mut h = harness_stepped(testing::normal_file(), SIZE, 0.01);
    h.run_steps(5);
    assert_eq!(
        shell::fullscreen_motion(&h.ctx),
        shell::FullscreenMotion::default()
    );
    h.state_mut().vm.fullscreen = true;
    h.step();
    let first = shell::fullscreen_motion(&h.ctx);
    assert!(
        first.enter < 1.0 && first.band < 1.0 && first.overlay < 1.0,
        "{first:?}"
    );
    // Done after the open token and a frame or two.
    let frames = (theme::MENU_OPEN_S / 0.01).ceil() as usize + 3;
    h.run_steps(frames);
    let on = shell::fullscreen_motion(&h.ctx);
    assert_eq!((on.enter, on.band, on.overlay), (1.0, 1.0, 1.0));
    // Leaving runs the view back down over the close token, and the chrome shows in the window layout.
    h.state_mut().vm.fullscreen = false;
    h.run_steps(3);
    let mid = shell::fullscreen_motion(&h.ctx);
    assert!(mid.enter > 0.0 && mid.enter < 1.0, "{mid:?}");
    assert!(
        shows(&h, labels::SETTINGS),
        "the window layout draws at once"
    );
    let frames = (theme::MENU_CLOSE_S / 0.01).ceil() as usize + 3;
    h.run_steps(frames);
    assert_eq!(shell::fullscreen_motion(&h.ctx).enter, 0.0);
}

/// The Tab key gives the focus to a button, and the view keys still work. Only a text field
/// takes them.
#[test]
fn view_keys_work_after_the_tab_key() {
    for fullscreen in [false, true] {
        let mut vm = testing::normal_file();
        vm.fullscreen = fullscreen;
        vm.picture.alpha = true;
        let mut h = app(vm);
        h.key_press(Key::Tab);
        h.run_steps(2);
        let focused = |h: &Harness<App>| h.ctx.memory(|m| m.focused()).is_some();
        assert!(focused(&h), "Tab gives the focus to a control");
        h.state_mut().actions.clear();
        for key in [Key::S, Key::G, Key::A, Key::F, Key::E, Key::P] {
            h.key_press(key);
        }
        h.key_press_modifiers(Modifiers::ALT, Key::Num1);
        h.run_steps(2);
        assert!(focused(&h), "the control keeps the focus");
        let got = &h.state().actions;
        for want in [
            Aids {
                false_color: true,
                ..Aids::default()
            },
            Aids {
                peaking: true,
                ..Aids::default()
            },
        ] {
            assert!(
                got.contains(&Action::SetAids(want)),
                "{fullscreen} {want:?}"
            );
        }
        // The safe frames are for the window layout only.
        assert_eq!(got.contains(&Action::SetGuides(true)), !fullscreen);
        for want in [
            Action::SetScopeOverlay(true),
            Action::SetAlphaView(AlphaView::Key),
            Action::SetFullscreen(!fullscreen),
            Action::ToggleSolo(1),
        ] {
            // The meters read Alt+1, and in fullscreen the overlay shows them.
            assert!(got.contains(&want), "{want:?} in {got:?}");
        }
    }
}

#[test]
fn meter_and_zoom_keys_work_after_the_tab_key() {
    let mut h = app(full());
    h.key_press(Key::Tab);
    h.run_steps(2);
    h.state_mut().shell.view.framing.zoom = 4.0;
    h.key_press(Key::M);
    h.key_press_modifiers(Modifiers::SHIFT, Key::Num0);
    h.run_steps(2);
    assert!(h.state().shell.view.overlay_hidden);
    assert!(h.state().shell.view.framing.is_fit());
}

#[derive(Debug)]
struct File(std::path::PathBuf);

impl egui::DroppedFile for File {
    fn path(&self) -> &std::path::Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("not readable in tests".into())
    }
}

#[test]
fn a_file_dropped_on_a_fullscreen_window_opens() {
    let left = pos2(400.0, 500.0);
    let mut h = app(full());
    h.state_mut().vm.drop = Some(DropHover {
        pointer: Some(left),
    });
    h.run_steps(2);
    assert!(shows(&h, labels::PLAY_IN_THIS_WINDOW) && shows(&h, labels::OPEN_NEW_WINDOW));
    // Above the transport band and the meters: only the text of the overlay comes after its fill.
    let shapes = &h.output().shapes;
    let fill = shapes.iter().rposition(|c| {
        matches!(&c.shape, egui::Shape::Rect(r) if r.rect == window() && r.fill == theme::SURFACE_BASE)
    });
    let fill = fill.expect("the overlay covers the window");
    let above = shapes[fill..]
        .iter()
        .filter(|c| matches!(c.shape, egui::Shape::Text(_)))
        .count();
    assert_eq!(above, 4, "two titles and two lines");

    h.input_mut()
        .dropped_files
        .push(std::sync::Arc::new(File("/synthetic/b.mov".into())));
    h.step();
    assert!(
        h.state()
            .actions
            .contains(&Action::OpenFile("/synthetic/b.mov".into())),
        "{:?}",
        h.state().actions
    );
}

/// Fullscreen has no place for them, and an open panel that does not show would hold the picture.
#[test]
fn fullscreen_closes_the_settings_and_shortcuts_panels() {
    let mut h = app(testing::normal_file());
    h.state_mut().shell.view.settings_open = true;
    h.state_mut().shell.view.shortcuts_open = true;
    h.run_steps(2);
    h.state_mut().vm.fullscreen = true;
    h.run_steps(2);
    let view = &h.state().shell.view;
    assert!(!view.settings_open && !view.shortcuts_open);
}

#[test]
fn false_color_legend_shows_in_fullscreen() {
    let mut vm = testing::normal_file();
    vm.fullscreen = true;
    vm.picture.aids.false_color = true;
    let mut h = app(vm);
    h.run_steps(2);
    let want = anyplay_ui::panels::view_aids::band_text(anyplay_scopes::Band::Skin);
    assert!(texts(&h).contains(&want), "{want}");
}
