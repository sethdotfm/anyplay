//! The alarm sidebar of SPEC 7.4: a record of every alarm that happened, worst first.

use crate::action::Action;
use crate::labels;
use crate::model::{EventKind, Evidence, Fault, FaultKind, Level, Occurrence, ViewModel};
use crate::panels::timeline::timecode_at;
use crate::shell::{Cx, EventKey};
use crate::theme::{self, TextToken};
use crate::widgets::{focus_ring, font};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Color32, CornerRadius, Galley, Key, Pos2, Rect, Role, ScrollArea, Sense, Ui, Vec2, WidgetInfo,
};
use std::sync::Arc;

/// One sidebar entry: a kind and channel set with its lines of text and its press target.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub level: Level,
    pub kind: String,
    pub data: Option<String>,
    /// "3 TIMES, FIRST", only above one occurrence.
    pub count: Option<String>,
    pub time: Option<String>,
    /// "TO ..." for a range, "FROM ..." (in `time`) for an active fault.
    pub to: Option<String>,
    /// What the operator can do about it. A caution line in `status-warn`, last.
    pub hint: Option<String>,
    /// Seconds of the first start. `None` for a state of the whole file.
    pub first: Option<f64>,
    pub evidence: Evidence,
    /// Links the entry to its marks on the timeline. `None` for a state of the whole file.
    pub key: Option<EventKey>,
}

impl Entry {
    /// The lines top to bottom, with the style of each (UX revision, section C).
    fn lines(&self) -> Vec<(&str, &TextToken, Color32)> {
        let mut out = vec![(self.kind.as_str(), &theme::LABEL, theme::now().text)];
        let small = &theme::METER_SCALE;
        if let Some(d) = &self.data {
            out.push((d, small, theme::now().text_muted));
        }
        for l in [&self.count, &self.time, &self.to].into_iter().flatten() {
            out.push((l, small, theme::now().text));
        }
        if let Some(h) = &self.hint {
            out.push((h, small, theme::now().status_warn));
        }
        out
    }

    fn label(&self) -> String {
        self.lines()
            .iter()
            .map(|(t, ..)| *t)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// The faults that an `Occurrence` records. A live fault of these kinds is a duplicate of its
/// occurrence; it is an entry of its own only when no occurrence covers it.
fn event_kind(kind: &FaultKind) -> Option<(EventKind, Option<usize>)> {
    match kind {
        FaultKind::ChClip(n) => Some((EventKind::Clip, Some(*n))),
        FaultKind::ChNoSignal(n) => Some((EventKind::NoSignal, Some(*n))),
        FaultKind::TruePeak => Some((EventKind::TruePeak, None)),
        FaultKind::FramesMissingInFile => Some((EventKind::FramesMissingInFile, None)),
        FaultKind::DecodeError => Some((EventKind::DecodeError, None)),
        _ => None,
    }
}

fn covered(fault: &Fault, occurrences: &[Occurrence]) -> bool {
    let Some((kind, channel)) = event_kind(&fault.kind) else {
        return false;
    };
    occurrences
        .iter()
        .any(|o| o.kind == kind && channel.is_none_or(|n| o.channels.contains(&n)))
}

fn signed_db(db: f32, unit: &str) -> String {
    let sign = if db.is_sign_negative() {
        labels::MINUS
    } else {
        "+"
    };
    format!("{sign}{:.1} {unit}", db.abs())
}

/// "CH 2", "CH 1+2", "CH 1-16" for a run, "CH 1,3,5" otherwise.
fn channels_text(channels: &[usize]) -> Option<String> {
    let (first, last) = (*channels.first()?, *channels.last()?);
    let run = channels.windows(2).all(|w| w[1] == w[0] + 1);
    let list = match channels.len() {
        1 => first.to_string(),
        2 if run => format!("{first}+{last}"),
        _ if run => format!("{first}-{last}"),
        _ => channels
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(","),
    };
    Some(labels::CH.replace("{n}", &list))
}

pub fn occurrence_entry(vm: &ViewModel, o: &Occurrence) -> Entry {
    let kind = match o.kind {
        EventKind::Clip => labels::CLIP,
        EventKind::TruePeak => labels::TRUE_PEAK_WARNING,
        EventKind::NoSignal => labels::NO_SIGNAL,
        EventKind::FramesMissingInFile => labels::FRAMES_MISSING_IN_FILE,
        EventKind::PlayerDroppedFrames => labels::PLAYER_DROPPED_FRAMES,
        EventKind::DecodeError => labels::DECODE_ERROR,
        EventKind::OutOfTarget => labels::OUT_OF_TARGET,
        EventKind::StreamNoSignal => labels::NO_SIGNAL,
    };
    let peak = o.peak_db.map(|p| {
        let unit = if o.kind == EventKind::TruePeak {
            labels::DBTP
        } else {
            labels::DBFS
        };
        signed_db(p, unit)
    });
    let frames = o.frames.map(labels::frames_count);
    let data = match o.kind {
        EventKind::Clip | EventKind::TruePeak => [channels_text(&o.channels), peak]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(labels::SEPARATOR),
        EventKind::NoSignal => channels_text(&o.channels).unwrap_or_default(),
        EventKind::OutOfTarget => String::new(),
        EventKind::FramesMissingInFile
        | EventKind::PlayerDroppedFrames
        | EventKind::DecodeError => frames.unwrap_or_default(),
        EventKind::StreamNoSignal => String::new(),
    };
    let start = timecode_at(&vm.transport, o.first_start);
    // The event has no end while it is active. A range shows only when the end differs from the
    // start as the operator reads them.
    let (time, to) = match o.first_end {
        None => (labels::from_time(&start), None),
        Some(end) => {
            let end = timecode_at(&vm.transport, end);
            let to = (end != start).then(|| labels::to_time(&end));
            (start, to)
        }
    };
    // Gate on the setting, not the decoder in use: a codec with no hardware decoder or a track
    // with alpha decodes in software with the setting on, and the operator can do nothing.
    // A decode that cannot keep up says so with its rate: the setting may not help, as for a
    // codec with no hardware decoder.
    let hint = match (o.kind, vm.slow_decode) {
        (EventKind::PlayerDroppedFrames, Some((measured, rate))) => {
            Some(labels::decode_slow(measured, rate))
        }
        (EventKind::PlayerDroppedFrames, None) if !vm.settings.hardware_decode => {
            Some(labels::TURN_ON_HARDWARE_DECODE.to_owned())
        }
        _ => None,
    };
    Entry {
        level: o.level(),
        kind: kind.to_owned(),
        data: (!data.is_empty()).then_some(data),
        count: (o.count > 1).then(|| labels::times_first(o.count)),
        time: Some(time),
        to,
        hint,
        first: Some(o.first_start),
        evidence: Evidence::Time(o.first_start),
        key: Some(EventKey {
            kind: o.kind,
            channels: o.channels.clone(),
        }),
    }
}

fn fault_entry(vm: &ViewModel, f: &Fault) -> Entry {
    Entry {
        level: f.level(),
        kind: f.label(),
        data: None,
        count: None,
        time: f.first_time.map(|t| timecode_at(&vm.transport, t)),
        to: None,
        hint: None,
        first: f.first_time,
        evidence: f.evidence(),
        key: None,
    }
}

/// The record in display order: warnings, then cautions. In a level, states of the whole file
/// first, then by the time of the first occurrence.
pub fn entries(vm: &ViewModel) -> Vec<Entry> {
    let mut out: Vec<Entry> = vm
        .faults
        .iter()
        .filter(|f| !covered(f, &vm.occurrences))
        .map(|f| fault_entry(vm, f))
        .chain(vm.occurrences.iter().map(|o| occurrence_entry(vm, o)))
        .collect();
    out.sort_by(|a, b| {
        let rank = |l: Level| match l {
            Level::Warning => 0,
            Level::Caution => 1,
            Level::Info => 2,
        };
        rank(a.level)
            .cmp(&rank(b.level))
            .then(a.first.is_some().cmp(&b.first.is_some()))
            .then_with(|| a.first.unwrap_or(0.0).total_cmp(&b.first.unwrap_or(0.0)))
    });
    out
}

fn level_color(level: Level) -> Color32 {
    match level {
        Level::Info => theme::now().text_muted,
        Level::Caution => theme::now().lamp_warn,
        Level::Warning => theme::now().lamp_error,
    }
}

fn wrapped(ui: &Ui, text: &str, token: &TextToken, color: Color32, width: f32) -> Arc<Galley> {
    let mut job =
        LayoutJob::single_section(text.to_owned(), TextFormat::simple(font(token), color));
    job.wrap.max_width = width.max(0.0);
    ui.painter().layout_job(job)
}

fn go_to_evidence(cx: &mut Cx, entry: &Entry) {
    match entry.evidence {
        Evidence::Time(t) => cx.actions.push(Action::SeekTo(t)),
        Evidence::Tab(tab) => {
            cx.view.tab = tab;
            cx.actions.push(Action::ShowTab(tab));
        }
        Evidence::Nothing => {}
    }
}

/// The dark "NO ALARM" annunciator. It holds the column so that the picture does not move.
fn no_alarm(ui: &mut Ui, width: f32) {
    let (row, _) =
        ui.allocate_exact_size(Vec2::new(width, theme::ANNUNCIATOR_HEIGHT), Sense::hover());
    let response = ui.interact(row, ui.scope_id().with("no_alarm"), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, false, labels::NO_ALARM));
    let radius = CornerRadius::same(theme::RADIUS_CONTROL as u8);
    let painter = ui.painter();
    painter.rect_filled(row, radius, theme::now().surface_base);
    crate::widgets::border(painter, row, radius, theme::now().edge_soft);
    let g = painter.layout_no_wrap(
        labels::NO_ALARM.to_owned(),
        font(&theme::LABEL),
        theme::now().text_disabled,
    );
    painter.galley(row.center() - g.size() / 2.0, g, theme::now().text_disabled);
}

/// What a row reports for one frame.
struct RowResult {
    pressed: bool,
    hovered: bool,
}

/// One entry. `linked` is true while a mark of the entry is hovered on the timeline.
fn row(ui: &mut Ui, entry: &Entry, width: f32, linked: bool) -> RowResult {
    let label = entry.label();
    let pad = theme::SPACE_4;
    let text_left = theme::ALARM_LEVEL_BAR_WIDTH + pad;
    let text_w = width - text_left - pad;
    let lines: Vec<(Arc<Galley>, Color32)> = entry
        .lines()
        .into_iter()
        .map(|(t, token, color)| (wrapped(ui, t, token, color, text_w), color))
        .collect();
    let content_h: f32 = lines.iter().map(|(g, _)| g.size().y).sum();
    let height = content_h + 2.0 * theme::ALARM_ENTRY_PAD_Y;

    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.scope_id().with(("alarm", &label)), sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &label));

    let hovered = enabled && response.hovered();
    let fill = if hovered || linked {
        theme::now().surface_hover
    } else {
        theme::now().surface_control
    };
    let r = theme::RADIUS_CONTROL as u8;
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(r), fill);
    let bar = Rect::from_min_size(
        rect.min,
        Vec2::new(theme::ALARM_LEVEL_BAR_WIDTH, rect.height()),
    );
    let bar_radius = CornerRadius {
        nw: r,
        sw: r,
        ne: 0,
        se: 0,
    };
    painter.rect_filled(bar, bar_radius, level_color(entry.level));
    if linked {
        crate::widgets::border(painter, rect, CornerRadius::same(r), theme::now().accent);
    }
    let mut y = rect.top() + theme::ALARM_ENTRY_PAD_Y;
    let x = rect.left() + text_left;
    for (galley, color) in lines {
        let h = galley.size().y;
        painter.galley(Pos2::new(x, y), galley, color);
        y += h;
    }

    // A hover on a mark brings its entry into view; the pointer on the entry itself needs no scroll.
    if linked && !hovered {
        ui.scroll_to_rect(rect, None);
    }
    if !enabled {
        return RowResult {
            pressed: false,
            hovered: false,
        };
    }
    if response.has_focus() {
        focus_ring(ui, rect);
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let key = response.has_focus()
        && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
    let pointer =
        response.hovered() && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
    RowResult {
        pressed: pointer || key,
        hovered,
    }
}

/// Draws the sidebar inside `rect`. The column scrolls when the rows do not fit.
pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let pad = theme::ALARM_SIDEBAR_PAD;
    let width = (rect.width() - 2.0 * pad).max(0.0);
    ScrollArea::vertical()
        .id_salt("alarm_sidebar")
        .auto_shrink([false, false])
        .max_height((rect.height() - crate::panels::picture::minimap_reserved(cx, rect)).max(0.0))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.add_space(pad);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    let list = entries(cx.vm);
                    if list.is_empty() {
                        no_alarm(ui, width);
                        return;
                    }
                    for (i, entry) in list.iter().enumerate() {
                        if i > 0 {
                            ui.add_space(theme::ALARM_ENTRY_GAP);
                        }
                        let linked = entry.key.is_some() && entry.key == cx.view.hovered_event;
                        let result = row(ui, entry, width, linked);
                        if result.hovered && entry.key.is_some() {
                            cx.view.hovering_event = entry.key.clone();
                        }
                        if result.pressed {
                            go_to_evidence(cx, entry);
                        }
                    }
                });
            });
            ui.add_space(pad);
        });
}
