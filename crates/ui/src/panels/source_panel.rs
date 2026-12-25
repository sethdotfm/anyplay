//! The CAMERA panel of SPEC 7.11: DEVICE, then what that device can do, then OPEN. It opens from
//! OPEN CAMERA under OPEN, and from the live input bar next to it.

use crate::action::Action;
use crate::labels;
use crate::shell::{Cx, opens_below};
use crate::source::{self, Change, Formats, Source, SourceKind, SourceMode, Sources};
use crate::theme;
use crate::widgets::button::{Button, Size, compact_width};
use crate::widgets::menu::{Item, Menu};
use crate::widgets::{at, caret, focus_ring, font};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align2, Area, CornerRadius, EventFilter, Frame, Id, Key, Margin, Modifiers, Order,
    PointerButton, Rect, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picker {
    Device,
    Size,
    Rate,
    Color,
    Audio,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum FocusOn {
    Picker(Picker),
    Open,
}

/// The choices of the panel that are not open yet. They are kept by device id, because the list
/// changes under them.
#[derive(Clone, Debug, Default)]
pub struct SourceForm {
    pub open: bool,
    /// Opened from the live input bar, so the panel sits next to the band.
    from_bar: bool,
    id: Option<String>,
    /// Kept so a device that leaves still has its name.
    name: String,
    /// `None` is the default of the device.
    mode: Option<SourceMode>,
    /// `None` is the default, `Some(None)` is NO AUDIO.
    audio: Option<Option<String>>,
    /// The old value of SIZE, FRAME RATE and COLOR, where another choice moved it.
    was: [Option<String>; 3],
    list: Option<Picker>,
    /// The row of the open list that has the keyboard.
    cursor: usize,
    focus: Option<FocusOn>,
}

impl SourceForm {
    /// Opens at the source in use or the last one, with OPEN focused, so Enter opens it.
    pub fn show(&mut self) {
        *self = SourceForm {
            open: true,
            focus: Some(FocusOn::Open),
            ..SourceForm::default()
        };
    }

    /// As `show`, from a field of the live input bar.
    pub fn show_at(&mut self, picker: Picker) {
        self.show();
        self.from_bar = true;
        self.focus = Some(FocusOn::Picker(picker));
    }

    pub fn close(&mut self) {
        *self = SourceForm::default();
    }

    pub fn from_bar(&self) -> bool {
        self.from_bar
    }

    pub fn open_list(&self) -> Option<Picker> {
        self.list
    }

    /// Esc: closes the open list, else the panel. False when nothing was open.
    pub fn escape(&mut self) -> bool {
        if let Some(picker) = self.list.take() {
            self.focus = Some(FocusOn::Picker(picker));
            true
        } else if self.open {
            self.close();
            true
        } else {
            false
        }
    }
}

/// What OPEN would open.
struct Draft<'a> {
    source: &'a Source,
    mode: Option<SourceMode>,
    audio: Option<String>,
    was: [Option<String>; 3],
    /// The input that the pairing wants and the list does not have.
    missing_audio: Option<&'a str>,
}

fn draft<'a>(form: &SourceForm, sources: &'a Sources, source: &'a Source) -> Draft<'a> {
    let in_use = sources.in_use.as_ref().filter(|u| u.id == source.id);
    let (base_mode, base_audio) = match in_use {
        Some(u) => (u.mode, u.audio.as_ref().map(|a| a.id.clone())),
        None => (source.last_mode, source.default_audio.clone()),
    };
    let wanted = form.mode.or(base_mode);
    let mode = source::default_mode(source.modes(), wanted);
    let mut was = form.was.clone();
    // A mode that the device no longer has.
    if let (Some(want), Some(got), None) = (wanted, mode, form.mode) {
        was = moved(want, got);
    }
    let listed = |id: &str| source.audio.iter().any(|a| a.id == id);
    let missing_audio = match in_use {
        Some(u) => u
            .audio
            .as_ref()
            .filter(|a| !listed(&a.id))
            .map(|a| a.name.as_str()),
        None => source.missing_audio.as_deref(),
    }
    .filter(|_| form.audio.is_none());
    let audio = form
        .audio
        .clone()
        .unwrap_or(base_audio)
        .filter(|id| listed(id));
    Draft {
        source,
        mode,
        audio,
        was,
        missing_audio,
    }
}

/// The old value of each picker that differs.
fn moved(from: SourceMode, to: SourceMode) -> [Option<String>; 3] {
    let size = (from.width, from.height);
    [
        (size != (to.width, to.height)).then(|| source::size_label(size)),
        (source::rate_number(from.fps) != source::rate_number(to.fps))
            .then(|| source::rate_label(from.fps)),
        (from.color != to.color).then(|| source::color_label(from.color).to_owned()),
    ]
}

fn differs(draft: &Draft, sources: &Sources) -> bool {
    let Some(u) = sources.in_use.as_ref().filter(|u| u.running) else {
        return true;
    };
    let same_mode = match (u.mode, draft.mode) {
        (Some(a), Some(b)) => source::same_mode(&a, &b),
        // A source with no pickers reports its format, which is not a choice.
        (_, b) => b.is_none(),
    };
    u.id != draft.source.id || !same_mode || u.audio.as_ref().map(|a| &a.id) != draft.audio.as_ref()
}

/// A line that stops or explains the open.
struct Note {
    text: &'static str,
    help: Option<&'static str>,
    blocks: bool,
}

fn notes(draft: Option<&Draft>, sources: &Sources) -> Vec<Note> {
    let mut out = Vec::new();
    let mut push = |text, help, blocks| out.push(Note { text, help, blocks });
    if sources.list_failed {
        push(labels::DEVICE_LIST_FAILED, None, false);
    }
    let Some(d) = draft else { return out };
    let local = d.source.kind != SourceKind::Ndi;
    if !d.source.playable {
        push(labels::CARD_CANNOT_PLAY, None, true);
    }
    if d.source.busy {
        push(labels::IN_USE, None, false);
    }
    if d.source.kind == SourceKind::Camera && sources.camera_denied {
        let help = if cfg!(windows) {
            labels::HELP_CAMERA_WINDOWS
        } else {
            labels::HELP_CAMERA_MAC
        };
        push(labels::NO_CAMERA_PERMISSION, Some(help), true);
    }
    if local && d.audio.is_some() && sources.audio_denied {
        let help = if cfg!(windows) {
            labels::HELP_AUDIO_INPUT_WINDOWS
        } else {
            labels::HELP_AUDIO_INPUT_MAC
        };
        push(labels::NO_AUDIO_INPUT_PERMISSION, Some(help), true);
    }
    out
}

fn picker_id(picker: Picker) -> Id {
    Id::NULL.with(("source_field", picker as u8))
}

/// Draws the panel next to `anchor` (the OPEN button, or the band) when it is open.
pub fn show(ui: &mut Ui, cx: &mut Cx, anchor: Rect) {
    if !cx.view.source.open {
        return;
    }
    if cx.vm.live_wait.is_some() {
        cx.view.source.close();
        return;
    }
    let ctx = ui.ctx().clone();
    let from_bar = cx.view.source.from_bar;
    let (pos, pivot) = if from_bar && !opens_below(&ctx, anchor) {
        (
            pos2(
                anchor.left() + theme::SPACE_5,
                anchor.top() - theme::SPACE_2,
            ),
            Align2::LEFT_BOTTOM,
        )
    } else {
        let inset = if from_bar { theme::SPACE_5 } else { 0.0 };
        (
            pos2(anchor.left() + inset, anchor.bottom() + theme::SPACE_2),
            Align2::LEFT_TOP,
        )
    };
    let mut list_rect = None;
    let area = Area::new(Id::NULL.with("source_panel"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .pivot(pivot)
        .constrain(true)
        .show(&ctx, |ui| {
            Frame::new()
                .fill(theme::now().surface_overlay)
                .stroke(Stroke::new(theme::STROKE, theme::now().edge_hard))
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
                    body(ui, cx, inner, &mut list_rect);
                });
        });
    // Tab stays in the panel and its list, which are above this layer.
    ctx.memory_mut(|m| m.set_modal_layer(area.response.layer_id));
    let keep = [Some(area.response.rect), list_rect, Some(anchor)];
    let pressed_outside = ctx.input(|i| {
        i.pointer.button_pressed(PointerButton::Primary)
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !keep.iter().flatten().any(|r| r.contains(p)))
    });
    if pressed_outside {
        cx.view.source.close();
    }
}

/// The names of the rows, so every control starts at one x.
const NAMES: [&str; 5] = [
    labels::DEVICE,
    labels::SIZE,
    labels::FRAME_RATE,
    labels::SCOPE_COLOR,
    labels::AUDIO_IN,
];

/// The content of one row.
enum Value {
    /// One choice only, or a fact: text, not a list.
    Text(String),
    Pick {
        value: String,
        detail: &'static str,
        rows: Vec<Row>,
        selected: Option<usize>,
    },
}

struct Row {
    label: String,
    detail: &'static str,
    rule_above: bool,
    pick: Pick,
}

#[derive(Clone)]
enum Pick {
    Source(String),
    Mode(Change),
    Audio(Option<String>),
}

fn device_value(draft: Option<&Draft>, form: &SourceForm, sources: &Sources) -> Value {
    let mut ordered: Vec<&Source> = sources.list.iter().collect();
    ordered.sort_by_key(|s| s.kind);
    let rows: Vec<Row> = ordered
        .iter()
        .enumerate()
        .map(|(i, s)| Row {
            label: s.name.clone(),
            detail: s.kind.label(),
            rule_above: i > 0 && ordered[i - 1].kind != s.kind,
            pick: Pick::Source(s.id.clone()),
        })
        .collect();
    let selected = draft.and_then(|d| ordered.iter().position(|s| s.id == d.source.id));
    let value = draft.map_or_else(|| form.name.clone(), |d| d.source.name.clone());
    if rows.is_empty() {
        return Value::Text(labels::NO_SOURCE_FOUND.to_owned());
    }
    Value::Pick {
        value,
        detail: draft.map_or("", |d| d.source.kind.label()),
        rows,
        selected,
    }
}

/// A list when there is something to choose, else the value as text.
fn choice(value: String, detail: &'static str, rows: Vec<Row>, selected: Option<usize>) -> Value {
    if rows.len() < 2 {
        Value::Text(value)
    } else {
        Value::Pick {
            value,
            detail,
            rows,
            selected,
        }
    }
}

fn mode_rows(draft: &Draft, sources: &Sources) -> Vec<(Picker, Value)> {
    let modes = draft.source.modes();
    if draft.source.formats == Formats::FromSource {
        let in_use = sources.in_use.as_ref().filter(|u| u.id == draft.source.id);
        let fact = |v: Option<&Option<String>>| {
            Value::Text(
                v.and_then(Clone::clone)
                    .unwrap_or_else(|| labels::SET_BY_SOURCE.to_owned()),
            )
        };
        return vec![
            (Picker::Size, fact(in_use.map(|u| &u.size))),
            (Picker::Rate, fact(in_use.map(|u| &u.rate))),
        ];
    }
    let Some(mode) = draft.mode else {
        return vec![(Picker::Size, Value::Text(labels::NOT_LISTED.to_owned()))];
    };
    let at = (mode.width, mode.height);

    let sizes = source::sizes(modes);
    let size_rows = sizes
        .iter()
        .map(|s| Row {
            label: source::size_label(*s),
            detail: source::aspect_label(*s),
            rule_above: false,
            pick: Pick::Mode(Change::Size(s.0, s.1)),
        })
        .collect();

    let rates = source::rates(modes, at);
    let rate_rows = rates
        .iter()
        .map(|r| Row {
            label: source::rate_label(*r),
            detail: "",
            rule_above: false,
            pick: Pick::Mode(Change::Rate(*r)),
        })
        .collect();

    let colors = source::colors(modes, at, mode.fps);
    let color_rows = colors
        .iter()
        .map(|c| Row {
            label: source::color_label(*c).to_owned(),
            detail: "",
            rule_above: false,
            pick: Pick::Mode(Change::Color(*c)),
        })
        .collect();

    let near = |a: f64| (a - mode.fps).abs() < 0.005;
    vec![
        (
            Picker::Size,
            choice(
                source::size_label(at),
                source::aspect_label(at),
                size_rows,
                sizes.iter().position(|s| *s == at),
            ),
        ),
        (
            Picker::Rate,
            choice(
                source::rate_label(mode.fps),
                "",
                rate_rows,
                rates.iter().position(|r| near(*r)),
            ),
        ),
        (
            Picker::Color,
            choice(
                source::color_label(mode.color).to_owned(),
                "",
                color_rows,
                colors.iter().position(|c| *c == mode.color),
            ),
        ),
    ]
}

fn audio_value(draft: &Draft) -> Value {
    let inputs = &draft.source.audio;
    let mut rows: Vec<Row> = inputs
        .iter()
        .map(|a| Row {
            label: a.name.clone(),
            detail: "",
            rule_above: false,
            pick: Pick::Audio(Some(a.id.clone())),
        })
        .collect();
    rows.push(Row {
        label: labels::NO_AUDIO.to_owned(),
        detail: "",
        rule_above: false,
        pick: Pick::Audio(None),
    });
    let selected = draft
        .audio
        .as_ref()
        .and_then(|id| inputs.iter().position(|a| &a.id == id))
        .unwrap_or(inputs.len());
    choice(rows[selected].label.clone(), "", rows, Some(selected))
}

fn body(ui: &mut Ui, cx: &mut Cx, width: f32, list_rect: &mut Option<Rect>) {
    let sources = &cx.vm.sources;
    let form = &mut cx.view.source;
    if form.id.is_none()
        && let Some(s) = sources.start()
    {
        form.id = Some(s.id.clone());
    }
    let source = form.id.as_deref().and_then(|id| sources.get(id));
    if let Some(s) = source {
        form.name.clone_from(&s.name);
    }
    let gone = form.id.is_some() && source.is_none();
    let draft = source.map(|s| draft(form, sources, s));

    // Tab leaves a list, and the arrows move in it.
    if let Some(picker) = form.list
        && ui.input(|i| i.key_pressed(Key::Tab))
    {
        form.list = None;
        form.focus = Some(FocusOn::Picker(picker));
    }

    let mut rows = vec![(Picker::Device, device_value(draft.as_ref(), form, sources))];
    if let Some(d) = &draft {
        rows.extend(mode_rows(d, sources));
        rows.push((Picker::Audio, audio_value(d)));
    }
    // A list that lost its choices while open.
    if form.list.is_some_and(|open| {
        !rows
            .iter()
            .any(|(p, v)| *p == open && matches!(v, Value::Pick { .. }))
    }) {
        form.list = None;
    }

    let names = NAMES
        .iter()
        .map(|n| {
            ui.painter()
                .layout_no_wrap((*n).to_owned(), font(&theme::SEGMENT), theme::now().text)
                .size()
                .x
        })
        .fold(0.0, f32::max)
        + theme::SPACE_6;
    // A wanted focus on a row that is text goes to OPEN.
    if let Some(FocusOn::Picker(want)) = form.focus
        && !rows
            .iter()
            .any(|(p, v)| *p == want && matches!(v, Value::Pick { .. }))
    {
        form.focus = Some(FocusOn::Open);
    }

    let mut picked = None;
    let mut open_list = None;
    for (picker, value) in &rows {
        let was = draft.as_ref().and_then(|d| {
            let i = match picker {
                Picker::Size => 0,
                Picker::Rate => 1,
                Picker::Color => 2,
                Picker::Audio => return d.missing_audio,
                Picker::Device => return None,
            };
            d.was[i].as_deref()
        });
        let name = NAMES[*picker as usize];
        let field = row(ui, width, names, name, *picker, value, was, form);
        if let (Some(field), Value::Pick { rows, selected, .. }) = (field, value)
            && form.list == Some(*picker)
        {
            open_list = Some((*picker, field, rows, *selected));
        }
    }
    if gone {
        line(
            ui,
            width,
            labels::DEVICE_DISCONNECTED,
            theme::now().status_warn,
        );
    }

    let notes = notes(draft.as_ref(), sources);
    for note in &notes {
        line(ui, width, note.text, theme::now().status_warn);
        if let Some(help) = note.help {
            line(ui, width, help, theme::now().text_muted);
        }
    }

    ui.add_space(theme::SPACE_4);
    let word = if sources.in_use.as_ref().is_some_and(|u| u.running) {
        labels::APPLY
    } else {
        labels::OPEN
    };
    let ready = draft
        .as_ref()
        .is_some_and(|d| differs(d, sources) && !notes.iter().any(|n| n.blocks));
    let (rect, _) = ui.allocate_exact_size(vec2(width, theme::CONTROL_H), Sense::hover());
    let w = compact_width(ui, word).max(theme::SPACE_10 * 3.0);
    let submit = Rect::from_min_size(
        pos2(rect.right() - w, rect.top()),
        vec2(w, theme::CONTROL_H),
    );
    let out = at(ui, submit, |ui| {
        Button::new(word)
            .size(Size::Compact)
            .width(w)
            .enabled(ready)
            .show(ui)
    });
    if form.focus == Some(FocusOn::Open) {
        if ready {
            out.response.request_focus();
            form.focus = None;
        } else if rows.iter().any(|(_, v)| matches!(v, Value::Pick { .. })) {
            form.focus = Some(FocusOn::Picker(Picker::Device));
        }
    }
    let submitted = ready && out.pressed;

    if let Some((picker, anchor, rows, selected)) = open_list {
        let (chosen, rect, dismissed) = list(ui, form, picker, anchor, rows, selected);
        *list_rect = Some(rect);
        if let Some(i) = chosen {
            picked = Some(rows[i].pick.clone());
            form.list = None;
            form.focus = Some(FocusOn::Picker(picker));
        } else if dismissed {
            form.list = None;
        }
    }

    match picked {
        Some(Pick::Source(id)) => {
            if form.id.as_deref() != Some(&id) {
                form.id = Some(id);
                form.mode = None;
                form.audio = None;
                form.was = Default::default();
            }
        }
        Some(Pick::Mode(change)) => {
            if let Some((d, now)) = draft.as_ref().and_then(|d| Some((d, d.mode?))) {
                let next = source::apply(d.source.modes(), now, change);
                let mut was = moved(now, next);
                // The value that the operator chose did not move by itself.
                was[match change {
                    Change::Size(..) => 0,
                    Change::Rate(_) => 1,
                    Change::Color(_) => 2,
                }] = None;
                form.mode = Some(next);
                form.was = was;
            }
        }
        Some(Pick::Audio(audio)) => form.audio = Some(audio),
        None => {}
    }

    if submitted && let Some(d) = draft {
        cx.actions.push(Action::OpenSource {
            id: d.source.id.clone(),
            mode: d.mode,
            audio: d.audio,
        });
        form.close();
    }
}

fn line(ui: &mut Ui, width: f32, text: &str, color: egui::Color32) {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat::simple(font(&theme::BODY), color),
    );
    job.wrap.max_width = width;
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(
        vec2(width, galley.size().y + theme::SPACE_3),
        Sense::hover(),
    );
    ui.painter().galley(
        pos2(rect.left(), rect.top() + theme::SPACE_3),
        galley,
        color,
    );
}

fn wrapped(ui: &Ui, text: &str, width: f32, color: egui::Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat::simple(font(&theme::BODY), color),
    );
    job.wrap.max_width = width.max(1.0);
    job.wrap.break_anywhere = false;
    ui.painter().layout_job(job)
}

/// One row: the name, then the value as text or as a field that opens a list. Returns the field.
#[allow(clippy::too_many_arguments)]
fn row(
    ui: &mut Ui,
    width: f32,
    names: f32,
    name: &str,
    picker: Picker,
    value: &Value,
    was: Option<&str>,
    form: &mut SourceForm,
) -> Option<Rect> {
    let column = width - names;
    let (text, detail, pick) = match value {
        Value::Text(t) => (t.as_str(), "", false),
        Value::Pick { value, detail, .. } => (value.as_str(), *detail, true),
    };
    let detail = (!detail.is_empty()).then(|| {
        ui.painter().layout_no_wrap(
            detail.to_owned(),
            font(&theme::TAG),
            theme::now().text_muted,
        )
    });
    let pad = theme::BUTTON_COMPACT_PAD_X;
    let room = column
        - 2.0 * pad
        - if pick { theme::CARET_ZONE } else { 0.0 }
        - detail.as_ref().map_or(0.0, |d| d.size().x + theme::SPACE_5);
    let galley = wrapped(ui, text, room, theme::now().text);
    let field_h = theme::CONTROL_H.max(galley.size().y + 2.0 * theme::SPACE_3);
    let note = was.map(|old| {
        ui.painter().layout_no_wrap(
            labels::was(old),
            font(&theme::LABEL),
            theme::now().text_muted,
        )
    });
    let note_h = note.as_ref().map_or(0.0, |n| n.size().y + theme::SPACE_2);
    let height = field_h + note_h + 2.0 * theme::SPACE_4;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let field = Rect::from_min_size(
        pos2(rect.left() + names, rect.top() + theme::SPACE_4),
        vec2(column, field_h),
    );
    let caption =
        ui.painter()
            .layout_no_wrap(name.to_owned(), font(&theme::SEGMENT), theme::now().text);
    ui.painter().galley(
        pos2(rect.left(), field.center().y - caption.size().y / 2.0),
        caption,
        theme::now().text,
    );

    let mut used = None;
    if pick {
        let open = form.list == Some(picker);
        let response = ui.interact(field, picker_id(picker), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        let fill = if response.hovered() || open {
            theme::now().surface_hover
        } else {
            theme::now().surface_control
        };
        let border = if open {
            theme::now().latch
        } else {
            theme::now().edge
        };
        let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
        ui.painter().rect_filled(field, radius, fill);
        crate::widgets::border(ui.painter(), field, radius, border);
        caret(
            ui.painter(),
            pos2(
                field.right() - theme::SPACE_4 - theme::CARET_WIDTH / 2.0,
                field.center().y,
            ),
            theme::now().text_muted,
        );
        if form.focus == Some(FocusOn::Picker(picker)) {
            response.request_focus();
            form.focus = None;
        }
        if response.has_focus() {
            focus_ring(ui, field);
        }
        let by_pointer =
            response.hovered() && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
        let by_key = !open
            && response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
        if by_pointer || by_key {
            if open {
                form.list = None;
            } else {
                form.list = Some(picker);
                form.cursor = match value {
                    Value::Pick { selected, .. } => selected.unwrap_or(0),
                    Value::Text(_) => 0,
                };
            }
        }
        used = Some(field);
    }
    let at = pos2(field.left() + pad, field.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, theme::now().text);
    if let Some(d) = detail {
        let right = if pick {
            field.right() - theme::CARET_ZONE - theme::SPACE_3
        } else {
            field.right() - pad
        };
        ui.painter().galley(
            pos2(right - d.size().x, field.center().y - d.size().y / 2.0),
            d,
            theme::now().text_muted,
        );
    }
    if let Some(n) = note {
        ui.painter().galley(
            pos2(field.left() + pad, field.bottom() + theme::SPACE_2),
            n,
            theme::now().text_muted,
        );
    }
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(theme::STROKE, theme::now().edge_soft),
    );
    used
}

fn list(
    ui: &mut Ui,
    form: &mut SourceForm,
    picker: Picker,
    anchor: Rect,
    rows: &[Row],
    selected: Option<usize>,
) -> (Option<usize>, Rect, bool) {
    let last = rows.len().saturating_sub(1);
    ui.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
            form.cursor = (form.cursor + 1).min(last);
        }
        if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
            form.cursor = form.cursor.saturating_sub(1);
        }
        if i.consume_key(Modifiers::NONE, Key::Home) {
            form.cursor = 0;
        }
        if i.consume_key(Modifiers::NONE, Key::End) {
            form.cursor = last;
        }
    });
    form.cursor = form.cursor.min(last);
    let items = rows
        .iter()
        .map(|r| {
            let item = Item::new(&r.label).rule_above(r.rule_above);
            if r.detail.is_empty() {
                item
            } else {
                item.detail(r.detail)
            }
        })
        .collect();
    let out = Menu::new(Id::NULL.with(("source_list", picker as u8)), anchor)
        .size(Size::Compact)
        .items(items)
        .selected(selected)
        .focus(Some(form.cursor))
        .filter(EventFilter {
            vertical_arrows: true,
            horizontal_arrows: true,
            ..EventFilter::default()
        })
        .show(ui);
    (out.chosen, out.rect, out.dismissed)
}
