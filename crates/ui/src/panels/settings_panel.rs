//! The SETTINGS panel of SPEC 7.12: one row for each setting, name at the left, state at the right.

use crate::action::{Action, Setting};
use crate::dock;
use crate::labels;
use crate::model::{
    AlphaBackground, Ballistics, CaptionColor, CaptionPosition, CaptionSettings, CaptionSize,
    CustomTarget, LoudnessTargetKind, PluginState, PortableState, ScrubMode, hex_color_text,
    parse_hex_color,
};
use crate::panels::loudness::value_text;
use crate::panels::meters::{VOLUME_HANDLE_W, VOLUME_TRACK_H, volume_handle_width};
use crate::shell::Cx;
use crate::theme;
use crate::theme::ThemeSetting;
use crate::widgets::button::{Button, Size, look};
use crate::widgets::menu::{Item, Menu};
use crate::widgets::segment::Segments;
use crate::widgets::{Elide, at, elide, font, menu};
use crate::workspace::{Place, Unit, Workspace};
use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{
    Align2, Area, Color32, CornerRadius, CursorIcon, Frame, Key, Margin, Order, PointerButton,
    Pos2, Rect, Role, Sense, Stroke, TextEdit, Ui, WidgetInfo, pos2, vec2,
};

const SETTINGS_SWITCH_SEGMENT_WIDTH_PAIR: [f32; 2] = [theme::SETTINGS_SWITCH_SEGMENT_WIDTH; 2];

fn segments<'a>(id: egui::Id, names: &'a [&'a str]) -> Segments<'a> {
    Segments::new(id, names).small()
}

/// ALPHA BACKGROUND: CHECKERBOARD is wider than the other three, which share the rest.
const ALPHA_WIDTHS: [f32; 4] = [128.0, 64.0, 64.0, 64.0];
/// BALLISTICS: DIGITAL PEAK is the widest word. The four add up to the control width.
const BALLISTICS_WIDTHS: [f32; 4] = [128.0, 48.0, 72.0, 72.0];
const SCRUB_WIDTHS: [f32; 2] = [80.0; 2];
const THEME_WIDTHS: [f32; 3] = [96.0, 80.0, 80.0];

/// An OFF and ON row.
fn switch_row(
    ui: &mut Ui,
    cx: &mut Cx,
    width: f32,
    name: &str,
    line: Option<&str>,
    on: bool,
    set: fn(bool) -> Setting,
) {
    row(ui, width, name, line, theme::CONTROL_H_SM, |ui| {
        let pressed = segments(ui.scope_id().with(name), &[labels::OFF, labels::ON])
            .chosen(Some(on as usize))
            .widths(&SETTINGS_SWITCH_SEGMENT_WIDTH_PAIR)
            .show(ui);
        if let Some(i) = pressed {
            cx.actions.push(Action::SetSetting(set(i == 1)));
        }
    });
}

/// Draws the panel under `button` when it is open, and closes it on a press outside (Esc is in `shell::close_topmost`).
/// `right` is where its right edge goes.
pub fn show(ui: &mut Ui, cx: &mut Cx, button: Rect, right: f32) {
    let open = cx.view.settings_open;
    if !open {
        cx.view.audio_output_open = false;
        cx.view.output_open = false;
        cx.view.loudness_target_open = false;
        cx.view.lut_menu_open = false;
        cx.view.portable_help_open = false;
        cx.view.lut_replace_open = false;
        cx.view.lut_more_open = false;
    }
    let ctx = ui.ctx().clone();
    let v = menu::presence(&ctx, ui.scope_id().with("settings_presence"), open);
    if v <= 0.0 {
        return;
    }
    let mut keep = vec![button];
    // While it closes the panel is still drawn, but clicks pass through it.
    let area = Area::new(ui.scope_id().with("settings_panel"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(
            right,
            button.bottom() + theme::SPACE_2 - menu::slide(v),
        ))
        .pivot(Align2::RIGHT_TOP)
        .constrain(false)
        .interactable(open)
        .show(&ctx, |ui| {
            ui.multiply_opacity(menu::fade(v));
            Frame::new()
                .fill(theme::now().surface_overlay)
                .stroke(Stroke::new(theme::STROKE, theme::now().shadow_rim))
                .shadow(theme::now().overlay_shadow())
                .corner_radius(CornerRadius::same(theme::RADIUS_PANEL as u8))
                .inner_margin(Margin::symmetric(
                    theme::SPACE_6 as i8,
                    theme::SPACE_4 as i8,
                ))
                .show(ui, |ui| {
                    let inner =
                        theme::SETTINGS_PANEL_WIDTH - 2.0 * (theme::SPACE_6 + theme::STROKE);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    ui.set_width(inner);
                    // The window caps the height; the frame's own padding and the gap under the button stay clear.
                    // The area remembers its last size as its room, so the minimum is the cap too.
                    let room = ctx.content_rect().bottom()
                        - (button.bottom() + theme::SPACE_2)
                        - 2.0 * (theme::SPACE_4 + theme::STROKE)
                        - theme::SPACE_4;
                    egui::ScrollArea::vertical()
                        .max_height(room.max(theme::SETTINGS_ROW_MIN_HEIGHT))
                        .min_scrolled_height(room.max(theme::SETTINGS_ROW_MIN_HEIGHT))
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                            // The solid bar takes its own width from the rows.
                            let width = ui.available_width();
                            rows(ui, cx, width, &mut keep);
                        });
                })
                .response
                .rect
        });
    keep.push(area.inner);

    let pressed_outside = open
        && ctx.input(|i| {
            i.pointer.button_pressed(PointerButton::Primary)
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !keep.iter().any(|r| r.contains(p)))
        });
    if pressed_outside {
        cx.view.settings_open = false;
        cx.view.audio_output_open = false;
        cx.view.output_open = false;
        cx.view.loudness_target_open = false;
    }
}

fn rows(ui: &mut Ui, cx: &mut Cx, width: f32, keep: &mut Vec<Rect>) {
    playback_rows(ui, cx, width);
    picture_rows(ui, cx, width, keep);
    audio_rows(ui, cx, width, keep);
    caption_rows(ui, cx, width);
    workspace_rows(ui, cx, width);
    app_rows(ui, cx, width);
    // The plugins come last: few operators use them, and today none is published.
    section(ui, width, labels::PLUGINS);
    decklink_row(ui, cx, width);
    ndi_row(ui, cx, width);
    if matches!(cx.vm.settings.decklink.state, PluginState::Installed { .. }) {
        output_row(ui, cx, width, keep);
    }
    portable_row(ui, cx, width);
    // The build is the last line, so a report can name it.
    let top_bar = &cx.vm.top_bar;
    if !top_bar.version.is_empty() {
        let build = top_bar
            .build
            .as_ref()
            .map(|b| (b.commit.as_str(), b.date.as_str()));
        let text = labels::build(&top_bar.version, build);
        let galley = ui
            .painter()
            .layout_no_wrap(text, font(&theme::BODY), theme::now().text_muted);
        let (rect, _) = ui.allocate_exact_size(
            vec2(width, galley.size().y + theme::SPACE_3 + theme::SPACE_2),
            Sense::hover(),
        );
        ui.painter().galley(
            pos2(rect.left(), rect.top() + theme::SPACE_3),
            galley,
            theme::now().text_muted,
        );
    }
}

fn playback_rows(ui: &mut Ui, cx: &mut Cx, width: f32) {
    // The panel's own padding is the space above the first heading.
    heading(ui, width, labels::PLAYBACK);
    let s = &cx.vm.settings;
    let (play, hardware) = (s.play_on_open, s.hardware_decode);
    let name = labels::PLAY_ON_OPEN;
    switch_row(ui, cx, width, name, None, play, Setting::PlayOnOpen);
    let scrub = cx.vm.settings.scrub;
    row(ui, width, labels::SCRUB, None, theme::CONTROL_H_SM, |ui| {
        let names = ScrubMode::ALL.map(ScrubMode::label);
        let pressed = segments(ui.scope_id().with(labels::SCRUB), &names)
            .chosen(ScrubMode::ALL.iter().position(|m| *m == scrub))
            .widths(&SCRUB_WIDTHS)
            .show(ui);
        if let Some(i) = pressed {
            cx.actions
                .push(Action::SetSetting(Setting::Scrub(ScrubMode::ALL[i])));
        }
    });
    switch_row(
        ui,
        cx,
        width,
        labels::HARDWARE_DECODE,
        Some(labels::HWDEC_NOTE),
        hardware,
        Setting::HardwareDecode,
    );
}

fn picture_rows(ui: &mut Ui, cx: &mut Cx, width: f32, keep: &mut Vec<Rect>) {
    section(ui, width, labels::PICTURE);
    let current = cx.vm.settings.alpha_background;
    row(
        ui,
        width,
        labels::ALPHA_BACKGROUND,
        None,
        theme::CONTROL_H_SM,
        |ui| {
            let names = AlphaBackground::ALL.map(AlphaBackground::label);
            let pressed = segments(ui.scope_id().with(labels::ALPHA_BACKGROUND), &names)
                .chosen(AlphaBackground::ALL.iter().position(|a| *a == current))
                .widths(&ALPHA_WIDTHS)
                .show(ui);
            if let Some(i) = pressed {
                let choice = AlphaBackground::ALL[i];
                cx.actions
                    .push(Action::SetSetting(Setting::AlphaBackground(choice)));
            }
        },
    );
    lut_rows(ui, cx, width, keep);
}

fn audio_rows(ui: &mut Ui, cx: &mut Cx, width: f32, keep: &mut Vec<Rect>) {
    section(ui, width, labels::AUDIO);
    audio_output_row(ui, cx, width, keep);
    let current = cx.vm.settings.ballistics;
    row(
        ui,
        width,
        labels::BALLISTICS,
        None,
        theme::CONTROL_H_SM,
        |ui| {
            let names = Ballistics::ALL.map(Ballistics::label);
            let pressed = segments(ui.scope_id().with(labels::BALLISTICS), &names)
                .chosen(Ballistics::ALL.iter().position(|b| *b == current))
                .widths(&BALLISTICS_WIDTHS)
                .show(ui);
            if let Some(i) = pressed {
                cx.actions
                    .push(Action::SetSetting(Setting::Ballistics(Ballistics::ALL[i])));
            }
        },
    );
    loudness_target_rows(ui, cx, width, keep);
}

/// The settings of the app itself, not of what it shows or plays.
fn app_rows(ui: &mut Ui, cx: &mut Cx, width: f32) {
    section(ui, width, labels::APPLICATION);
    let current = cx.vm.settings.theme;
    row(ui, width, labels::THEME, None, theme::CONTROL_H_SM, |ui| {
        let names = ThemeSetting::ALL.map(ThemeSetting::label);
        let pressed = segments(ui.scope_id().with(labels::THEME), &names)
            .chosen(ThemeSetting::ALL.iter().position(|t| *t == current))
            .widths(&THEME_WIDTHS)
            .show(ui);
        if let Some(i) = pressed {
            cx.actions
                .push(Action::SetSetting(Setting::Theme(ThemeSetting::ALL[i])));
        }
    });
    help_row(ui, cx, width);
}

/// HELP opens the documentation that ships with the app.
fn help_row(ui: &mut Ui, cx: &mut Cx, width: f32) {
    row(ui, width, labels::HELP, None, theme::CONTROL_H_SM, |ui| {
        let help = Button::new(labels::OPEN_HELP)
            .size(Size::Small)
            .width(theme::SETTINGS_CONTROL_WIDTH);
        if help.show(ui).pressed {
            cx.actions.push(Action::OpenHelp);
        }
    });
}

/// SIZE: four letters. The four add up to the control width.
const CAPTION_SIZE_WIDTHS: [f32; 4] = [80.0; 4];
const CAPTION_TEXT_WIDTHS: [f32; 3] = [64.0, 68.0, 48.0];
const CAPTION_POSITION_WIDTHS: [f32; 3] = [96.0, 112.0, 112.0];
const BOX_SWITCH_WIDTHS: [f32; 2] = [48.0; 2];
/// "100%" in the data type, at the right of the slider.
const PERCENT_WIDTH: f32 = 36.0;
/// The color inside the swatch button, from its edge.
const SWATCH_INSET: f32 = theme::SPACE_2;

/// One joined control of the CAPTIONS section: draws `names` with `chosen` latched and gives the
/// segment pressed.
fn caption_segments(
    ui: &mut Ui,
    salt: &str,
    names: &[&str],
    widths: &[f32],
    chosen: Option<usize>,
) -> Option<usize> {
    segments(ui.scope_id().with(("captions", salt)), names)
        .chosen(chosen)
        .widths(widths)
        .show(ui)
}

/// The CAPTIONS section (SPEC 7.12). Each press sends the whole set.
fn caption_rows(ui: &mut Ui, cx: &mut Cx, width: f32) {
    let c = cx.vm.settings.captions;
    let mut next: Option<CaptionSettings> = None;
    let switch = [labels::OFF, labels::ON];
    let h = theme::CONTROL_H_SM;
    section(ui, width, labels::CAPTIONS_NAME);
    row(ui, width, labels::POSITION, None, h, |ui| {
        let all = CaptionPosition::ALL;
        let at = all.iter().position(|v| *v == c.position);
        let names = all.map(CaptionPosition::label);
        let widths = &CAPTION_POSITION_WIDTHS;
        if let Some(i) = caption_segments(ui, labels::POSITION, &names, widths, at) {
            let position = all[i];
            next = Some(CaptionSettings { position, ..c });
        }
    });
    row(ui, width, labels::SIZE, None, h, |ui| {
        let all = CaptionSize::ALL;
        let at = all.iter().position(|v| *v == c.size);
        let names = all.map(CaptionSize::label);
        if let Some(i) = caption_segments(ui, labels::SIZE, &names, &CAPTION_SIZE_WIDTHS, at) {
            let size = all[i];
            next = Some(CaptionSettings { size, ..c });
        }
    });
    row(ui, width, labels::TEXT, None, h, |ui| {
        let all = CaptionColor::ALL;
        let at = all.iter().position(|v| *v == c.text);
        let names = all.map(CaptionColor::label);
        if let Some(i) = caption_segments(ui, labels::TEXT, &names, &CAPTION_TEXT_WIDTHS, at) {
            let text = all[i];
            next = Some(CaptionSettings { text, ..c });
        }
        ui.add_space(theme::SPACE_4);
        ui.spacing_mut().item_spacing.x = theme::SPACE_2;
        if let Some(hex) = hex_field(ui, c.hex) {
            let text = CaptionColor::Hex;
            next = Some(CaptionSettings { text, hex, ..c });
        }
        if swatch(ui, c.hex, cx.vm.settings.color_picker) {
            cx.actions.push(Action::PickColor);
        }
    });
    row(ui, width, labels::BOX, None, h, |ui| {
        let at = Some(usize::from(c.box_on));
        if let Some(i) = caption_segments(ui, labels::BOX, &switch, &BOX_SWITCH_WIDTHS, at) {
            let box_on = i == 1;
            next = Some(CaptionSettings { box_on, ..c });
        }
        ui.add_space(theme::SPACE_5);
        if let Some(box_opacity) = opacity_slider(ui, c.box_opacity, c.box_on) {
            next = Some(CaptionSettings { box_opacity, ..c });
        }
    });
    row(ui, width, labels::OUTLINE, None, h, |ui| {
        let at = Some(usize::from(c.outline));
        let widths = &SETTINGS_SWITCH_SEGMENT_WIDTH_PAIR;
        if let Some(i) = caption_segments(ui, labels::OUTLINE, &switch, widths, at) {
            let outline = i == 1;
            next = Some(CaptionSettings { outline, ..c });
        }
    });
    if let Some(n) = next {
        cx.actions.push(Action::SetSetting(Setting::Captions(n)));
    }
}

const PLACE_WIDTHS: [f32; 3] = [80.0; 3];

/// The WORKSPACE section (SPEC 7.12): where each unit is, for all that may leave the window.
fn workspace_rows(ui: &mut Ui, cx: &mut Cx, width: f32) {
    section(ui, width, labels::WORKSPACE);
    let h = theme::CONTROL_H_SM;
    // A scope has a row only while it is out of the SCOPES tab, and no HIDE: the tab turns it off.
    let out = |unit: Unit, w: &Workspace| match unit {
        Unit::Scope(kind) => !w.in_scopes_tab(kind),
        _ => !unit.always_shown(),
    };
    for unit in Unit::ALL {
        if !out(unit, &cx.view.workspace) {
            continue;
        }
        let scope = matches!(unit, Unit::Scope(_));
        row(ui, width, unit.label(), None, h, |ui| {
            // A scope that is beside the picture is not DOCK: DOCK puts it back in the tab.
            let at = match cx.view.workspace.place(unit) {
                None => (!scope).then_some(0),
                Some(Place::Floating(_)) => Some(1),
                Some(Place::Hidden) => Some(2),
            };
            let names = [labels::DOCK, labels::FLOAT, labels::HIDE];
            let count = if scope { 2 } else { 3 };
            let pressed = segments(ui.scope_id().with(("place", unit)), &names[..count])
                .chosen(at)
                .widths(&PLACE_WIDTHS[..count])
                .show(ui);
            let moved = match pressed.filter(|i| Some(*i) != at) {
                Some(0) => dock::put_back(cx, unit),
                Some(1) => cx.view.workspace.send_away(unit, Place::Floating(None)),
                Some(_) => cx.view.workspace.send_away(unit, Place::Hidden),
                None => false,
            };
            if moved {
                cx.actions.push(Action::WorkspaceChanged);
            }
        });
    }
    let changed = !cx.view.workspace.is_default()
        || cx.view.meter_height.is_some()
        || cx
            .view
            .right_width
            .is_some_and(|w| w != theme::RIGHT_COLUMN_WIDTH);
    row(ui, width, labels::FACT_ALL, None, h, |ui| {
        if Button::new(labels::RESTORE_DEFAULTS)
            .size(Size::Small)
            .width(theme::SETTINGS_CONTROL_WIDTH)
            .enabled(changed)
            .show(ui)
            .pressed
        {
            // Each scope goes back to the tab and shows there.
            for unit in Unit::ALL {
                if let Unit::Scope(_) = unit {
                    dock::put_back(cx, unit);
                }
            }
            cx.view.workspace = Workspace::default();
            // The chosen tab stays in front.
            cx.view.workspace.activate(Unit::Tab(cx.view.tab));
            cx.view.right_width = None;
            cx.view.meter_height = None;
            cx.actions.extend([
                Action::SetRightWidth(theme::RIGHT_COLUMN_WIDTH),
                Action::SetMeterHeight(None),
                Action::WorkspaceChanged,
            ]);
        }
    });
}

/// The operator's color as `#RRGGBB`, with room for the swatch after it. Gives a color as soon as the text is one;
/// text that is not a color goes back to the saved one when the field loses the focus.
fn hex_field(ui: &mut Ui, saved: [u8; 3]) -> Option<[u8; 3]> {
    let id = ui.scope_id().with("caption_hex");
    let mut text = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| hex_color_text(saved));
    let room = ui.available_width() - theme::CONTROL_H_SM - ui.spacing().item_spacing.x;
    let size = vec2(room, theme::CONTROL_H_SM);
    // The theme's smallest widget is 36 px, taller than the controls of this panel.
    ui.spacing_mut().interact_size.y = theme::CONTROL_H_SM;
    let response = ui.add_sized(
        size,
        TextEdit::singleline(&mut text)
            .id(id)
            .margin(Margin::symmetric(theme::SPACE_4 as i8, 0))
            .font(font(&theme::DATA))
            .align(Align2::LEFT_CENTER),
    );
    let mut out = None;
    if response.changed() {
        text = text
            .to_uppercase()
            .chars()
            .filter(|c| c.is_ascii_hexdigit() || *c == '#')
            .take(7)
            .collect();
        out = parse_hex_color(&text).filter(|hex| *hex != saved);
    }
    if response.gained_focus()
        && let Some(mut state) = TextEditState::load(ui.ctx(), id)
    {
        // All of it, so the next key or a paste replaces the old color.
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(0),
            CCursor::new(text.chars().count()),
        )));
        state.store(ui.ctx(), id);
    }
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
    } else if ui.data_mut(|d| d.remove_temp::<String>(id)).is_some() {
        // This frame painted the edit; the next one paints the saved color.
        ui.ctx().request_repaint();
    }
    out
}

/// The color as a button that opens the system color picker. Where there is none, the color alone.
fn swatch(ui: &mut Ui, color: [u8; 3], picker: bool) -> bool {
    let enabled = picker && ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let size = vec2(theme::CONTROL_H_SM, theme::CONTROL_H_SM);
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, labels::SELECT_COLOR));
    let hovered = enabled && response.hovered();
    let pressed = hovered && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary))
        || enabled
            && response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    let edge = if hovered {
        theme::now().text
    } else {
        theme::now().edge
    };
    ui.painter().rect_filled(
        rect.shrink(SWATCH_INSET),
        CornerRadius::same(2),
        theme::caption_hex(color),
    );
    crate::widgets::border(ui.painter(), rect, radius, edge);
    if enabled && response.has_focus() {
        crate::widgets::focus_ring(ui, rect);
    }
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if enabled {
        response.on_hover_text(labels::SELECT_COLOR);
    }
    pressed
}

/// BOX opacity in percent, drawn as the volume fader is. Gives the new value in whole steps.
fn opacity_slider(ui: &mut Ui, percent: u8, box_on: bool) -> Option<u8> {
    let enabled = box_on && ui.is_enabled();
    let size = vec2(ui.available_width(), theme::CONTROL_H_SM);
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Slider, enabled, labels::BOX_OPACITY));
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let half = VOLUME_HANDLE_W / 2.0;
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), VOLUME_TRACK_H))
        .with_min_x(rect.left() + half)
        .with_max_x(rect.right() - PERCENT_WIDTH - theme::SPACE_4 - half);
    let step = i32::from(CaptionSettings::BOX_OPACITY_STEP);
    let mut next = i32::from(percent);
    if enabled
        && (response.dragged() || response.is_pointer_button_down_on())
        && let Some(p) = response.interact_pointer_pos()
    {
        let fraction = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
        next = (fraction * 100.0 / step as f32).round() as i32 * step;
    }
    if enabled && response.has_focus() {
        next += step
            * ui.input(|i| {
                i.key_pressed(Key::ArrowRight) as i32 - i.key_pressed(Key::ArrowLeft) as i32
            });
        crate::widgets::focus_ring(ui, rect);
    }
    let next = next.clamp(0, 100) as u8;
    let ink = if enabled {
        theme::now().text
    } else {
        theme::now().text_disabled
    };
    let p = ui.painter();
    let radius = CornerRadius::same(2);
    let x = track.left() + f32::from(percent.min(100)) / 100.0 * track.width();
    p.rect_filled(track, radius, theme::now().edge);
    p.rect_filled(track.with_max_x(x), radius, ink);
    let grip = volume_handle_width(
        enabled,
        response.hovered(),
        response.is_pointer_button_down_on(),
    );
    p.rect_filled(
        Rect::from_center_size(
            pos2(x, track.center().y),
            vec2(grip, VOLUME_TRACK_H + 2.0 * theme::SPACE_2),
        ),
        radius,
        ink,
    );
    p.text(
        pos2(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        format!("{percent}%"),
        font(&theme::DATA),
        ink,
    );
    (next != percent).then_some(next)
}

/// One row: the name (and its line) at the left, `control` in the 320 px column at the right, a divider under.
fn row(
    ui: &mut Ui,
    width: f32,
    name: &str,
    line: Option<&str>,
    control_height: f32,
    control: impl FnOnce(&mut Ui),
) {
    let lines: Vec<_> = line
        .map(|l| (l, theme::now().text_muted))
        .into_iter()
        .collect();
    row_colored(ui, width, name, &lines, control_height, control);
}

/// As `row`, with the color of the line under the name.
fn row_colored(
    ui: &mut Ui,
    width: f32,
    name: &str,
    lines: &[(&str, Color32)],
    control_height: f32,
    control: impl FnOnce(&mut Ui),
) {
    let height = theme::SETTINGS_ROW_MIN_HEIGHT
        .max(control_height + 2.0 * theme::SPACE_4)
        .max(block_height(ui, lines.len()) + 2.0 * theme::SPACE_4);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    paint_name(ui, rect, name, lines);
    let column = control_column(rect);
    at(ui, column, control);
    divider(ui, rect);
}

/// As `row` with no line and no divider: the head of a group whose lines follow under it.
fn group_head(
    ui: &mut Ui,
    width: f32,
    name: &str,
    control_height: f32,
    control: impl FnOnce(&mut Ui),
) {
    let height = theme::SETTINGS_ROW_MIN_HEIGHT.max(control_height + 2.0 * theme::SPACE_4);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    paint_name(ui, rect, name, &[]);
    at(ui, control_column(rect), control);
}

/// The heading of a section: space above it, larger type than the row names, and a strong line
/// under it that the rows hang from.
fn section(ui: &mut Ui, width: f32, name: &str) {
    ui.add_space(theme::SPACE_8);
    heading(ui, width, name);
}

fn heading(ui: &mut Ui, width: f32, name: &str) {
    let (rect, _) =
        ui.allocate_exact_size(vec2(width, theme::SETTINGS_ROW_MIN_HEIGHT), Sense::hover());
    let color = theme::now().text;
    let name = ui
        .painter()
        .layout_no_wrap(name.to_owned(), font(&theme::BUTTON), color);
    ui.painter().galley(
        pos2(rect.left(), rect.center().y - name.size().y / 2.0),
        name,
        color,
    );
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - theme::STROKE_THICK / 2.0,
        Stroke::new(theme::STROKE_THICK, theme::now().edge),
    );
}

fn control_column(row: Rect) -> Rect {
    Rect::from_min_max(
        pos2(row.right() - theme::SETTINGS_CONTROL_WIDTH, row.top()),
        row.max,
    )
}

fn divider(ui: &Ui, row: Rect) {
    ui.painter().hline(
        row.x_range(),
        row.bottom() - 0.5,
        Stroke::new(theme::STROKE, theme::now().edge_soft),
    );
}

/// The name and the lines under it, centered on the row. Returns the block height.
fn paint_name(ui: &Ui, row: Rect, name: &str, lines: &[(&str, Color32)]) {
    let name =
        ui.painter()
            .layout_no_wrap(name.to_owned(), font(&theme::SEGMENT), theme::now().text);
    let lines: Vec<_> = lines
        .iter()
        .map(|(l, color)| {
            (
                ui.painter()
                    .layout_no_wrap((*l).to_owned(), font(&theme::BODY), *color),
                *color,
            )
        })
        .collect();
    let block = name.size().y + lines.iter().map(|(l, _)| l.size().y).sum::<f32>();
    let mut y = row.center().y - block / 2.0;
    let name_h = name.size().y;
    ui.painter()
        .galley(pos2(row.left(), y), name, theme::now().text);
    y += name_h;
    for (line, color) in lines {
        let h = line.size().y;
        ui.painter().galley(pos2(row.left(), y), line, color);
        y += h;
    }
}

/// The height of a name and `lines` lines of body text.
fn block_height(ui: &Ui, lines: usize) -> f32 {
    let h = |t: &theme::TextToken| {
        ui.painter()
            .layout_no_wrap(labels::LUT.to_owned(), font(t), theme::now().text)
            .size()
            .y
    };
    h(&theme::SEGMENT) + lines as f32 * h(&theme::BODY)
}

/// The device rows: the model's list, or SYSTEM DEVICE alone when it has none, so the list never opens empty.
fn devices(cx: &Cx) -> Vec<String> {
    let options = &cx.vm.settings.audio_output.options;
    if options.is_empty() {
        vec![labels::SYSTEM_DEVICE.to_owned()]
    } else {
        options.clone()
    }
}

/// What a press on a list row did this frame.
struct ListOut {
    toggled: bool,
    chosen: Option<usize>,
    closed: bool,
}

/// A row with a button that shows the chosen option and a list under it. `keep` gets the list's
/// rect, so a press in the list is not a press outside the panel.
fn list_row(
    ui: &mut Ui,
    width: f32,
    keep: &mut Vec<Rect>,
    name: &str,
    rows: &[String],
    chosen: Option<usize>,
    open: bool,
) -> ListOut {
    let chosen = chosen.filter(|i| *i < rows.len());
    let shown = rows[chosen.unwrap_or(0)].clone();
    let pad = theme::SPACE_5;
    let text_width = theme::SETTINGS_CONTROL_WIDTH - 3.0 * pad - theme::CARET_WIDTH;
    let galley = ui.painter().layout(
        shown.clone(),
        font(&theme::LABEL),
        theme::now().text,
        text_width,
    );
    let button_h = theme::CONTROL_H_SM.max(galley.size().y + 2.0 * theme::SPACE_3);
    let mut button = Rect::NOTHING;
    let mut toggled = false;
    row(ui, width, name, None, button_h, |ui| {
        let (rect, response) = ui.allocate_exact_size(
            vec2(theme::SETTINGS_CONTROL_WIDTH, button_h),
            Sense::click(),
        );
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &shown));
        let hovered = response.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            toggled = ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
        }
        let look = look(open, true, hovered, response.is_pointer_button_down_on());
        let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
        let painter = ui.painter();
        painter.rect_filled(rect, radius, look.fill);
        crate::widgets::border(painter, rect, radius, look.border);
        let galley = painter.layout(shown.clone(), font(&theme::LABEL), look.text, text_width);
        painter.galley(
            pos2(rect.left() + pad, rect.center().y - galley.size().y / 2.0),
            galley,
            look.text,
        );
        let c = pos2(
            rect.right() - pad - theme::CARET_WIDTH / 2.0,
            rect.center().y,
        );
        crate::widgets::caret(painter, c, look.text);
        if response.has_focus() {
            crate::widgets::focus_ring(ui, rect);
        }
        button = rect;
    });
    let mut out = ListOut {
        toggled,
        chosen: None,
        closed: false,
    };
    if open && !toggled {
        let menu = Menu::new(ui.scope_id().with(("list_row", name)), button)
            .size(Size::Small)
            .items(rows.iter().map(|d| Item::new(d)).collect())
            .selected(chosen)
            .show(ui);
        keep.push(menu.rect);
        out.chosen = menu.chosen;
        out.closed = menu.chosen.is_some() || menu.dismissed;
    }
    out
}

fn audio_output_row(ui: &mut Ui, cx: &mut Cx, width: f32, keep: &mut Vec<Rect>) {
    let rows = devices(cx);
    let selected = cx.vm.settings.audio_output.selected;
    let out = list_row(
        ui,
        width,
        keep,
        labels::AUDIO_OUTPUT,
        &rows,
        selected,
        cx.view.audio_output_open,
    );
    if out.toggled {
        let was_open = cx.view.audio_output_open;
        cx.view.audio_output_open = !was_open;
        if !was_open {
            cx.actions.push(Action::RefreshAudioOutputs);
        }
    }
    if let Some(i) = out.chosen {
        cx.actions.push(Action::SetSetting(Setting::AudioOutput(i)));
    }
    if out.closed {
        cx.view.audio_output_open = false;
    }
}

/// LOAD, CLEAR and REPLACE. Whole points, so that the row does not widen the panel by rounding.
const LUT_BUTTON_WIDTH: f32 = 84.0;
/// The "..." button takes what is left of the control column.
const LUT_MORE_WIDTH: f32 =
    theme::SETTINGS_CONTROL_WIDTH - 3.0 * (LUT_BUTTON_WIDTH + theme::SPACE_4);

/// The files of the LUT folder by name, then OPEN FILE for the system dialog.
fn lut_menu(
    ui: &mut Ui,
    cx: &mut Cx,
    library: &[std::path::PathBuf],
    anchor: Rect,
    keep: &mut Vec<Rect>,
) {
    let names: Vec<String> = library
        .iter()
        .map(|p| {
            p.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        })
        .collect();
    let mut items: Vec<Item> = names.iter().map(|n| Item::new(n)).collect();
    items.push(Item::new(labels::OPEN_FILE));
    let menu = Menu::new(ui.scope_id().with("lut_menu"), anchor)
        .size(Size::Small)
        .items(items)
        .show(ui);
    keep.push(menu.rect);
    match menu.chosen {
        Some(i) if i < library.len() => cx.actions.push(Action::LoadLutFile(library[i].clone())),
        Some(_) => cx.actions.push(Action::LoadLut),
        None => {}
    }
    if menu.chosen.is_some() || menu.dismissed {
        cx.view.lut_menu_open = false;
    }
}

/// The four slots by full name. A press puts the LUT in use in that slot.
fn replace_menu(
    ui: &mut Ui,
    cx: &mut Cx,
    names: &[&str],
    chosen: Option<usize>,
    anchor: Rect,
    keep: &mut Vec<Rect>,
) {
    let menu = Menu::new(ui.scope_id().with("lut_replace_menu"), anchor)
        .size(Size::Small)
        .items(names.iter().map(|n| Item::new(n)).collect())
        .selected(chosen)
        .show(ui);
    keep.push(menu.rect);
    if let Some(i) = menu.chosen {
        cx.actions.push(Action::ReplaceLutSlot(i));
    }
    if menu.chosen.is_some() || menu.dismissed {
        cx.view.lut_replace_open = false;
    }
}

/// The factory LUTs, then RESET ALL, which works when a slot holds something else.
fn more_menu(
    ui: &mut Ui,
    cx: &mut Cx,
    lut: &crate::model::LutView,
    anchor: Rect,
    keep: &mut Vec<Rect>,
) {
    let mut items: Vec<Item> = labels::TRANSFORMS.iter().map(|n| Item::new(n)).collect();
    let changed = lut.slots.iter().any(Option::is_some);
    items.push(
        Item::new(labels::RESET_ALL)
            .enabled(changed)
            .rule_above(true),
    );
    let in_use = labels::TRANSFORMS
        .iter()
        .position(|n| !lut.is_file && lut.name.as_deref() == Some(*n));
    let menu = Menu::new(ui.scope_id().with("lut_more_menu"), anchor)
        .size(Size::Small)
        .items(items)
        .selected(in_use)
        .show(ui);
    keep.push(menu.rect);
    match menu.chosen {
        Some(i) if i < labels::TRANSFORMS.len() => cx.actions.push(Action::LoadFactoryLut(i)),
        Some(_) => cx.actions.push(Action::ResetLutSlots),
        None => {}
    }
    if menu.chosen.is_some() || menu.dismissed {
        cx.view.lut_more_open = false;
    }
}

/// LUT with LOAD, CLEAR, REPLACE while a LUT is in use and "...", then the four slots. A failed
/// load names its reason in the warning color under the name, and the old LUT stays in use.
fn lut_rows(ui: &mut Ui, cx: &mut Cx, width: f32, keep: &mut Vec<Rect>) {
    let lut = cx.vm.settings.lut.clone();
    let fault = lut
        .fault
        .as_ref()
        .map(|reason| format!("{}. {reason}", labels::BAD_LUT_FILE));
    // The active name stays, and a fault goes under it.
    let mut lines: Vec<(&str, Color32)> = Vec::new();
    let room = width - theme::SETTINGS_CONTROL_WIDTH - theme::SPACE_4;
    let muted = theme::now().text_muted;
    let name = lut
        .name
        .as_ref()
        .map(|n| elide(ui, n, &theme::BODY, muted, room, Elide::Middle));
    if let Some(name) = &name {
        lines.push((name.text(), muted));
    }
    let status = lut.status.as_ref().map(super::color_tab::lut_status_text);
    if let Some((text, tone)) = &status {
        lines.push((text.as_str(), tone.color()));
    }
    if let Some(f) = &fault {
        lines.push((f.as_str(), theme::now().status_warn));
    }
    let mut load_rect = Rect::NOTHING;
    let mut toggled = false;
    let mut replace_rect = Rect::NOTHING;
    let mut replace_toggled = false;
    let mut more_rect = Rect::NOTHING;
    let mut more_toggled = false;
    let can_replace = lut.name.is_some();
    if !can_replace {
        cx.view.lut_replace_open = false;
    }
    row_colored(ui, width, labels::LUT, &lines, theme::CONTROL_H_SM, |ui| {
        let has = lut.name.is_some();
        let load = Button::new(labels::LOAD)
            .size(Size::Small)
            .width(LUT_BUTTON_WIDTH);
        let clear = Button::new(labels::CLEAR)
            .size(Size::Small)
            .width(LUT_BUTTON_WIDTH)
            .enabled(has);
        ui.spacing_mut().item_spacing.x = theme::SPACE_4;
        let menu_open = cx.view.lut_menu_open;
        let out = load.selected(menu_open).show(ui);
        load_rect = out.response.rect;
        if out.pressed {
            // With an empty LUT folder LOAD goes straight to the file dialog.
            if lut.library.is_empty() {
                cx.actions.push(Action::LoadLut);
            } else {
                cx.view.lut_menu_open = !menu_open;
                toggled = true;
            }
        }
        if clear.show(ui).pressed {
            cx.actions.push(Action::ClearLut);
        }
        if can_replace {
            let open = cx.view.lut_replace_open;
            let out = Button::new(labels::REPLACE)
                .size(Size::Small)
                .width(LUT_BUTTON_WIDTH)
                .help(labels::HELP_REPLACE)
                .selected(open)
                .show(ui);
            replace_rect = out.response.rect;
            if out.pressed {
                cx.view.lut_replace_open = !open;
                replace_toggled = true;
            }
        } else {
            // "..." stays at its place.
            ui.add_space(LUT_BUTTON_WIDTH + theme::SPACE_4);
        }
        let open = cx.view.lut_more_open;
        let out = Button::new(labels::MORE_MARK)
            .size(Size::Small)
            .width(LUT_MORE_WIDTH)
            .help(labels::HELP_FACTORY)
            .selected(open)
            .show(ui);
        more_rect = out.response.rect;
        if out.pressed {
            cx.view.lut_more_open = !open;
            more_toggled = true;
        }
    });
    if cx.view.lut_menu_open && !toggled {
        lut_menu(ui, cx, &lut.library, load_rect, keep);
    }
    let names: [&str; 4] =
        std::array::from_fn(|i| lut.slots[i].as_deref().unwrap_or(labels::TRANSFORMS[i]));
    if cx.view.lut_replace_open && !replace_toggled {
        replace_menu(ui, cx, &names, lut.slot, replace_rect, keep);
    }
    if cx.view.lut_more_open && !more_toggled {
        more_menu(ui, cx, &lut, more_rect, keep);
    }
    slot_row(ui, cx, width, &names, lut.slot);
}

/// LOG TO 709: one button for each slot, stacked, so a file name has the whole control width.
fn slot_row(ui: &mut Ui, cx: &mut Cx, width: f32, names: &[&str; 4], chosen: Option<usize>) {
    let step = theme::CONTROL_H_SM + theme::SPACE_3;
    let height = 4.0 * step - theme::SPACE_3;
    row(ui, width, labels::LOG_TO_709, None, height, |ui| {
        let column = ui.max_rect();
        let top = column.center().y - height / 2.0;
        for (i, name) in names.iter().enumerate() {
            let slot = Rect::from_min_size(
                pos2(column.left(), top + i as f32 * step),
                vec2(theme::SETTINGS_CONTROL_WIDTH, theme::CONTROL_H_SM),
            );
            let latched = chosen == Some(i);
            let pressed = at(ui, slot, |ui| {
                Button::new(name)
                    .size(Size::Small)
                    .width(slot.width())
                    .elide(Elide::Middle)
                    .selected(latched)
                    .show(ui)
                    .pressed
            });
            if pressed && !latched {
                cx.actions.push(Action::SetLutSlot(i));
            }
        }
    });
}

const HELP_BUTTON_WIDTH: f32 = 40.0;

/// PORTABLE SETTINGS: MAKE PORTABLE until the folder is in use, then ON. The ? opens the help
/// under the row, in the panel, so it adds no layer to the Escape order.
fn portable_row(ui: &mut Ui, cx: &mut Cx, width: f32) {
    let p = cx.vm.settings.portable.clone();
    if p.state == PortableState::Hidden {
        return;
    }
    section(ui, width, labels::PORTABLE);
    let was_open = cx.view.portable_help_open;
    group_head(
        ui,
        width,
        labels::PORTABLE_SETTINGS,
        theme::CONTROL_H_SM,
        |ui| {
            ui.spacing_mut().item_spacing.x = theme::SPACE_4;
            let action_width = theme::SETTINGS_CONTROL_WIDTH - HELP_BUTTON_WIDTH - theme::SPACE_4;
            if p.state == PortableState::On {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(action_width, theme::CONTROL_H_SM), Sense::hover());
                let text = theme::now().text;
                let galley =
                    ui.painter()
                        .layout_no_wrap(labels::ON.to_owned(), font(&theme::SEGMENT), text);
                let top = rect.center().y - galley.size().y / 2.0;
                ui.painter().galley(pos2(rect.left(), top), galley, text);
            } else if Button::new(labels::MAKE_PORTABLE)
                .size(Size::Small)
                .width(action_width)
                .show(ui)
                .pressed
            {
                cx.actions.push(Action::MakePortable);
            }
            let open = cx.view.portable_help_open;
            if Button::new(labels::HELP_MARK)
                .size(Size::Small)
                .width(HELP_BUTTON_WIDTH)
                .selected(open)
                .show(ui)
                .pressed
            {
                cx.view.portable_help_open = !open;
            }
        },
    );
    if let PortableState::Failed(reason) = &p.state {
        note(ui, width, labels::PORTABLE_FAILED, theme::now().status_warn);
        note(ui, width, reason, theme::now().status_warn);
    }
    if cx.view.portable_help_open {
        note(ui, width, labels::PORTABLE_HELP, theme::now().text_muted);
    }
    if cx.view.portable_help_open || p.state != PortableState::Off {
        note(ui, width, &p.folder, theme::now().text_muted);
    }
    let (rect, _) = ui.allocate_exact_size(vec2(width, theme::STROKE), Sense::hover());
    divider(ui, rect);
    // The row is near the end of the panel, so the help can open below the part that shows.
    if cx.view.portable_help_open && !was_open {
        ui.scroll_to_rect(rect, None);
    }
}

/// OUTPUT sends the picture to a DeckLink card. It shows only when the plugin is there.
fn output_row(ui: &mut Ui, cx: &mut Cx, width: f32, keep: &mut Vec<Rect>) {
    let options = &cx.vm.settings.output.options;
    let rows = if options.is_empty() {
        vec![labels::NO_OUTPUT.to_owned()]
    } else {
        options.clone()
    };
    let selected = cx.vm.settings.output.selected;
    let out = list_row(
        ui,
        width,
        keep,
        labels::OUTPUT,
        &rows,
        selected,
        cx.view.output_open,
    );
    if out.toggled {
        cx.view.output_open = !cx.view.output_open;
    }
    if let Some(i) = out.chosen {
        cx.actions.push(Action::SetSetting(Setting::Output(i)));
    }
    if out.closed {
        cx.view.output_open = false;
    }
}

/// What one plugin row shows. DeckLink and NDI share the row (ADR 0013).
struct PluginRow<'a> {
    name: &'static str,
    state: &'a PluginState,
    /// What the plugin adds and the link text of what to install first. The link opens `url`.
    help: (&'static str, &'static str),
    /// The download page of the driver or runtime that the plugin needs.
    url: &'static str,
    /// The line that says that driver or runtime is not on this computer.
    missing_line: &'static str,
    /// That driver or runtime is not on this computer.
    missing: bool,
    /// AnyPlay did not install it: the row says so, and OFF takes no press.
    by_hand: bool,
    /// A line that always shows under the row (a trademark line).
    note: Option<&'static str>,
}

/// INSTALL DECKLINK PLUGIN.
fn decklink_row(ui: &mut Ui, cx: &mut Cx, width: f32) {
    let d = cx.vm.settings.decklink.clone();
    let row = PluginRow {
        name: labels::INSTALL_DECKLINK_PLUGIN,
        state: &d.state,
        help: (labels::DECKLINK_HELP_HEAD, labels::DECKLINK_LINK),
        url: labels::BLACKMAGIC_DOWNLOAD_URL,
        missing_line: labels::DECKLINK_NO_DRIVER,
        missing: d.driver_missing,
        by_hand: false,
        note: None,
    };
    if let Some(on) = plugin_row(ui, width, &row) {
        cx.actions
            .push(Action::SetSetting(Setting::InstallDecklink(on)));
    }
}

/// INSTALL NDI PLUGIN, with the attribution line that the NDI SDK license asks for.
fn ndi_row(ui: &mut Ui, cx: &mut Cx, width: f32) {
    let n = cx.vm.settings.ndi.clone();
    let row = PluginRow {
        name: labels::INSTALL_NDI_PLUGIN,
        state: &n.state,
        help: (labels::NDI_HELP_HEAD, labels::NDI_LINK),
        url: labels::NDI_DOWNLOAD_URL,
        missing_line: labels::NDI_NO_RUNTIME,
        missing: n.runtime_missing,
        by_hand: n.by_hand,
        note: Some(labels::NDI_TRADEMARK),
    };
    if let Some(on) = plugin_row(ui, width, &row) {
        cx.actions.push(Action::SetSetting(Setting::InstallNdi(on)));
    }
}

/// The box, the state at its right, and under it the reason, the note or the link. Returns the
/// box's new value when the operator pressed it.
fn plugin_row(ui: &mut Ui, width: f32, p: &PluginRow) -> Option<bool> {
    let on = matches!(
        p.state,
        PluginState::Installed { .. } | PluginState::Installing
    );
    let mut pressed = None;
    let available = *p.state != PluginState::NotAvailable;
    group_head(ui, width, p.name, theme::CONTROL_H_SM, |ui| {
        // Nothing to install, or not AnyPlay's to remove: the switch takes no press.
        ui.add_enabled_ui(available && !p.by_hand, |ui| {
            pressed = segments(ui.scope_id().with(p.name), &[labels::OFF, labels::ON])
                .chosen(Some(on as usize))
                .widths(&SETTINGS_SWITCH_SEGMENT_WIDTH_PAIR)
                .show(ui)
                .map(|i| i == 1);
        });
        let origin = pos2(
            ui.min_rect().left() + 2.0 * theme::SETTINGS_SWITCH_SEGMENT_WIDTH + theme::SPACE_5,
            ui.min_rect().center().y,
        );
        let (text, color) = match p.state {
            PluginState::NotInstalled => {
                (labels::NOT_INSTALLED.to_owned(), theme::now().text_muted)
            }
            PluginState::Installing => (labels::INSTALLING.to_owned(), theme::now().text_muted),
            PluginState::Installed { version } => (labels::installed(version), theme::now().text),
            PluginState::Failed { .. } => (labels::FAILED.to_owned(), theme::now().status_warn),
            PluginState::NotAvailable => {
                (labels::NOT_AVAILABLE.to_owned(), theme::now().text_muted)
            }
        };
        let mut x = origin.x;
        if *p.state == PluginState::Installing {
            let size = theme::CONTROL_H_SM / 2.0;
            let rect = Rect::from_center_size(pos2(x + size / 2.0, origin.y), vec2(size, size));
            egui::Spinner::new().size(size).paint_at(ui, rect);
            ui.ctx().request_repaint();
            x += size + theme::SPACE_3;
        }
        let galley = ui
            .painter()
            .layout_no_wrap(text, font(&theme::LABEL), color);
        let top = origin.y - galley.size().y / 2.0;
        ui.painter().galley(pos2(x, top), galley, color);
    });
    if let PluginState::Failed { reason } = p.state {
        note(ui, width, reason, theme::now().text);
    }
    if !available {
        note(ui, width, labels::PLUGIN_NOT_PUBLISHED, theme::now().text);
    }
    if p.by_hand {
        note(ui, width, labels::PLUGIN_BY_HAND, theme::now().text);
    }
    if p.missing {
        note(ui, width, p.missing_line, theme::now().text);
    }
    help_with_link(ui, width, p.help, p.url);
    if let Some(line) = p.note {
        note(ui, width, line, theme::now().text_muted);
    }
    // One divider under the whole group, with space above it, so the next group reads as new.
    let (rect, _) = ui.allocate_exact_size(vec2(width, theme::SPACE_6), Sense::hover());
    divider(ui, rect);
    pressed
}

/// A help line with a link in it, at body size, wrapped across the row. The link is underlined,
/// takes the accent color and opens `url` in the system browser.
fn help_with_link(ui: &mut Ui, width: f32, (what, link): (&str, &str), url: &str) {
    use egui::text::{LayoutJob, TextFormat};
    let plain = |color| TextFormat::simple(font(&theme::BODY), color);
    let accent = theme::now().accent;
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    // The sentence that says what the plugin adds, then a line that names what to install first.
    let head = labels::plugin_help_head(what);
    let tail = labels::plugin_help_tail();
    job.append(&head, 0.0, plain(theme::now().text_muted));
    job.append(
        link,
        0.0,
        TextFormat {
            underline: Stroke::new(theme::STROKE, accent),
            ..plain(accent)
        },
    );
    job.append(&tail, 0.0, plain(theme::now().text_muted));
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(
        vec2(width, galley.size().y + theme::SPACE_4),
        Sense::hover(),
    );
    // One hit rect for each row that the link covers; the link is one row unless the row is narrow.
    let first = head.chars().count();
    let last = first + link.chars().count();
    let mut start = 0;
    for (n, row) in galley.rows.iter().enumerate() {
        let end = start + row.glyphs.len() + usize::from(row.ends_with_newline);
        let (from, to) = (first.max(start), last.min(end));
        if from < to {
            let x = |i: usize| {
                row.glyphs
                    .get(i - start)
                    .map_or(row.rect().right(), |g| g.pos.x)
            };
            let hit = Rect::from_min_max(
                pos2(rect.left() + x(from), rect.top() + row.min_y()),
                pos2(rect.left() + x(to), rect.top() + row.max_y()),
            );
            let id = ui.scope_id().with(("help_link", link, n));
            let response = ui.interact(hit, id, Sense::click());
            response.widget_info(|| WidgetInfo::labeled(Role::Link, true, link));
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if response.clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        }
        start = end;
    }
    ui.painter()
        .galley(rect.left_top(), galley, theme::now().text_muted);
}

/// A wrapped line of text across the whole row, under the row above it.
fn note(ui: &mut Ui, width: f32, text: &str, color: egui::Color32) {
    let galley = ui
        .painter()
        .layout(text.to_owned(), font(&theme::BODY), color, width);
    let (rect, _) = ui.allocate_exact_size(
        vec2(width, galley.size().y + theme::SPACE_4),
        Sense::hover(),
    );
    ui.painter().galley(rect.left_top(), galley, color);
}

/// LOUDNESS TARGET: a list like AUDIO OUTPUT. CUSTOM adds a row for each of its three values, each
/// with - and + around the value, so the setting needs no text field.
fn loudness_target_rows(ui: &mut Ui, cx: &mut Cx, width: f32, keep: &mut Vec<Rect>) {
    let current = cx.vm.settings.loudness_target;
    let open = cx.view.loudness_target_open;
    let mut button = Rect::NOTHING;
    let mut pressed = false;
    let pad = theme::SPACE_5;
    row(
        ui,
        width,
        labels::LOUDNESS_TARGET,
        None,
        theme::CONTROL_H_SM,
        |ui| {
            let (rect, response) = ui.allocate_exact_size(
                vec2(theme::SETTINGS_CONTROL_WIDTH, theme::CONTROL_H_SM),
                Sense::click(),
            );
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, current.label()));
            let hovered = response.hovered();
            if hovered {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                pressed = ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
            }
            let look = look(open, true, hovered, response.is_pointer_button_down_on());
            let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
            let painter = ui.painter();
            painter.rect_filled(rect, radius, look.fill);
            crate::widgets::border(painter, rect, radius, look.border);
            let galley =
                painter.layout_no_wrap(current.label().to_owned(), font(&theme::LABEL), look.text);
            painter.galley(
                pos2(rect.left() + pad, rect.center().y - galley.size().y / 2.0),
                galley,
                look.text,
            );
            let c = pos2(
                rect.right() - pad - theme::CARET_WIDTH / 2.0,
                rect.center().y,
            );
            crate::widgets::caret(painter, c, look.text);
            if response.has_focus() {
                crate::widgets::focus_ring(ui, rect);
            }
            button = rect;
        },
    );
    if pressed {
        cx.view.loudness_target_open = !open;
    }
    if cx.view.loudness_target_open {
        let out = Menu::new(ui.scope_id().with("loudness_target_menu"), button)
            .size(Size::Small)
            .items(
                LoudnessTargetKind::ALL
                    .iter()
                    .map(|k| Item::new(k.label()))
                    .collect(),
            )
            .selected(LoudnessTargetKind::ALL.iter().position(|k| *k == current))
            .show(ui);
        keep.push(out.rect);
        if let Some(i) = out.chosen {
            cx.actions.push(Action::SetSetting(Setting::LoudnessTarget(
                LoudnessTargetKind::ALL[i],
            )));
        }
        if out.chosen.is_some() || out.dismissed {
            cx.view.loudness_target_open = false;
        }
    }
    if current != LoudnessTargetKind::Custom {
        return;
    }
    let c = cx.vm.settings.custom_target;
    type Step = fn(CustomTarget, i32) -> CustomTarget;
    let rows: [(&str, String, Step); 3] = [
        (
            labels::INTEGRATED,
            format!(
                "{} {}",
                value_text(c.integrated_tenths as f32 / 10.0, false),
                labels::LUFS
            ),
            CustomTarget::step_integrated,
        ),
        (
            labels::TOLERANCE,
            format!(
                "{} {}",
                value_text(c.tolerance_tenths as f32 / 10.0, false),
                labels::LU
            ),
            CustomTarget::step_tolerance,
        ),
        (
            labels::TRUE_PEAK_LIMIT,
            format!(
                "{} {}",
                value_text(c.true_peak_tenths as f32 / 10.0, false),
                labels::DBTP
            ),
            CustomTarget::step_true_peak,
        ),
    ];
    for (name, value, step) in rows {
        row(ui, width, name, None, theme::CONTROL_H_SM, |ui| {
            let names = [labels::DECREASE, value.as_str(), labels::INCREASE];
            let pressed = segments(ui.scope_id().with(("custom", name)), &names)
                .widths(&[56.0, theme::SETTINGS_CONTROL_WIDTH - 112.0, 56.0])
                .show(ui);
            let direction = match pressed {
                Some(0) => -1,
                Some(2) => 1,
                _ => return,
            };
            cx.actions
                .push(Action::SetSetting(Setting::CustomTarget(step(
                    c, direction,
                ))));
        });
    }
}
