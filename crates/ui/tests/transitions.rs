use anyplay_ui::shell::{ViewState, close_topmost};
use anyplay_ui::widgets::menu::{self, Item, Menu};
use anyplay_ui::{fonts, theme};
use egui::{Id, Key, Pos2, Rect, ThemePreference, vec2};
use egui_kittest::{Harness, kittest::Queryable};

/// 30 ms a step, so a 150 ms fade takes five steps.
const STEP: f32 = 0.03;

struct Seen {
    palette: Vec<theme::Palette>,
    panel_fill: Vec<egui::Color32>,
}

fn theme_harness() -> Harness<'static, Seen> {
    Harness::builder()
        .with_step_dt(STEP)
        .with_max_steps(30)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, s: &mut Seen| {
                theme::begin_frame(ui);
                s.palette.push(theme::now());
                s.panel_fill
                    .push(ui.ctx().global_style().visuals.panel_fill);
            },
            Seen {
                palette: Vec::new(),
                panel_fill: Vec::new(),
            },
        )
}

#[test]
fn theme_change_blends_the_palette_over_150_ms() {
    let mut h = theme_harness();
    h.run();
    assert_eq!(theme::now(), theme::DARK, "the first frame never fades");
    h.state_mut().palette.clear();
    h.state_mut().panel_fill.clear();
    h.ctx.set_theme(ThemePreference::Light);
    for _ in 0..8 {
        h.step();
    }
    let fills: Vec<_> = h.state().palette.iter().map(|p| p.surface_base).collect();
    let (dark, light) = (theme::DARK.surface_base, theme::LIGHT.surface_base);
    // Mid-fade the colors are neither palette, and they move toward light as time passes.
    // The frame that sees the change shows the old palette; the fade moves from the next one.
    assert_ne!(fills[1], dark, "the fade starts at once");
    assert_ne!(fills[1], light);
    assert_ne!(fills[3], light, "not done at about 100 ms");
    let lum = |c: egui::Color32| u32::from(c.r()) + u32::from(c.g()) + u32::from(c.b());
    assert!(
        fills.windows(2).all(|w| lum(w[0]) <= lum(w[1])),
        "{fills:?}"
    );
    assert_eq!(fills[7], light, "done after about 200 ms: {fills:?}");
    // Ease-out: the first half of the time covers more than half of the way.
    let half = lum(fills[2]) - lum(dark);
    let whole = lum(light) - lum(dark);
    assert!(half * 2 > whole, "{half} of {whole} at about 75 ms");
    // egui's own style follows the same blend.
    let styled = &h.state().panel_fill;
    assert_ne!(styled[2], theme::DARK.surface_raised);
    assert_ne!(styled[2], theme::LIGHT.surface_raised);
}

#[test]
fn theme_change_ends_on_the_exact_new_palette() {
    let mut h = theme_harness();
    h.run();
    for (setting, want) in [
        (ThemePreference::Light, theme::LIGHT),
        (ThemePreference::Dark, theme::DARK),
        (ThemePreference::Light, theme::LIGHT),
    ] {
        h.ctx.set_theme(setting);
        h.run();
        assert_eq!(theme::now(), want);
        assert_eq!(*h.state().palette.last().unwrap(), want);
        assert_eq!(
            h.state().panel_fill.last().copied(),
            Some(want.surface_raised),
            "the egui style ends exact"
        );
    }
    // A change that reverses half way ends exact too.
    h.ctx.set_theme(ThemePreference::Dark);
    h.step();
    h.step();
    h.step();
    h.ctx.set_theme(ThemePreference::Light);
    h.run();
    assert_eq!(theme::now(), theme::LIGHT);
}

#[test]
fn picture_tokens_do_not_fade() {
    // The blend covers the `Palette` fields only, and none of them is an `ap-` token.
    assert!(
        theme::DARK
            .colors()
            .iter()
            .all(|(n, _)| !n.starts_with("ap-"))
    );
    let mut h = theme_harness();
    h.run();
    h.ctx.set_theme(ThemePreference::Light);
    h.step();
    h.step();
    assert_ne!(theme::now(), theme::DARK, "the chrome is mid-fade");
    assert_ne!(theme::now(), theme::LIGHT);
    // The `ap-` tokens are constants that no blend reads, so they hold during and after.
    let surround = theme::AP_VIDEO_SURROUND;
    h.run();
    assert_eq!(theme::AP_VIDEO_SURROUND, surround);
    assert!(
        theme::COLORS.iter().any(|(n, _)| n.starts_with("ap-")),
        "the ap- tokens exist apart from the palette"
    );
}

struct MenuState {
    view: ViewState,
    chosen: Vec<usize>,
}

fn menu_id() -> Id {
    Id::NULL.with("transition_menu")
}

fn menu_harness() -> Harness<'static, MenuState> {
    Harness::builder()
        .with_size(vec2(400.0, 300.0))
        .with_step_dt(0.02)
        .with_max_steps(30)
        .with_accessibility_check(false)
        .with_context_setup(|ctx| {
            theme::apply(ctx);
            fonts::install(ctx);
        })
        .build_ui_state(
            |ui, s: &mut MenuState| {
                if ctx_escape(ui) {
                    close_topmost(&mut s.view);
                }
                if s.view.open_menu {
                    let anchor = Rect::from_min_size(Pos2::new(20.0, 20.0), vec2(80.0, 36.0));
                    let out = Menu::new(menu_id(), anchor)
                        .items(vec![Item::new("ALPHA"), Item::new("BRAVO")])
                        .show(ui);
                    s.chosen.extend(out.chosen);
                }
            },
            MenuState {
                view: ViewState::default(),
                chosen: Vec::new(),
            },
        )
}

fn ctx_escape(ui: &egui::Ui) -> bool {
    ui.input(|i| i.key_pressed(Key::Escape))
}

fn presence(h: &Harness<MenuState>) -> f32 {
    menu::presence_value(&h.ctx, menu_id().with("presence"))
}

#[test]
fn menu_opens_with_a_fade_and_takes_input_at_once() {
    let mut h = menu_harness();
    h.run();
    h.state_mut().view.open_menu = true;
    h.step();
    let first = presence(&h);
    assert!(first < 0.5, "the first frame starts the fade: {first}");
    assert!(!menu::shown(&h.ctx).is_empty(), "the menu is there at once");
    // A press while the fade runs chooses the row.
    h.step();
    assert!(presence(&h) < 0.5);
    h.get_by_label("BRAVO").click();
    h.step();
    h.step();
    assert!(presence(&h) < 1.0);
    assert_eq!(h.state().chosen, vec![1]);
    h.run();
    assert_eq!(presence(&h), 1.0);
}

#[test]
fn escape_closes_a_menu_mid_animation() {
    let mut h = menu_harness();
    h.run();
    h.state_mut().view.open_menu = true;
    h.step();
    h.step();
    let mid = presence(&h);
    assert!((0.0..1.0).contains(&mid), "{mid}");
    h.key_press(Key::Escape);
    h.step();
    assert!(!h.state().view.open_menu, "Escape closes it at once");
    assert!(menu::shown(&h.ctx).is_empty(), "no menu takes input now");
    // The fade-out runs from where the open stopped, and ends at nothing.
    h.step();
    assert!(presence(&h) < mid);
    h.run();
    assert_eq!(presence(&h), 0.0);
    // A new open right after a close is not blocked.
    h.state_mut().view.open_menu = true;
    h.step();
    h.state_mut().view.open_menu = false;
    h.step();
    h.state_mut().view.open_menu = true;
    h.step();
    assert!(!menu::shown(&h.ctx).is_empty());
    h.get_by_label("ALPHA").click();
    h.step();
    h.step();
    assert_eq!(h.state().chosen, vec![0]);
}

#[test]
fn no_repaint_requested_when_nothing_animates() {
    let mut h = menu_harness();
    assert!(h.run_ok().is_some());
    h.state_mut().view.open_menu = true;
    h.step();
    assert!(h.run_ok().is_some(), "the open settles");
    assert_eq!(h.run(), 1, "an open menu at rest asks for no repaint");
    h.state_mut().view.open_menu = false;
    assert!(h.run_ok().is_some(), "the close settles");
    assert_eq!(h.run(), 1, "a closed menu at rest asks for no repaint");
    h.ctx.set_theme(ThemePreference::Light);
    assert!(h.run_ok().is_some(), "the theme change settles");
    assert_eq!(h.run(), 1, "a settled theme asks for no repaint");
}
