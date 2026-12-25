//! The OPEN STREAM panel of SPEC 5.8: a URL, the choices of its protocol, and the recent URLs.
//! It opens from the OPEN menu and closes on Esc, a press outside, or a stream that opens.

use crate::action::Action;
use crate::labels;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::Elide;
use crate::widgets::button::{Button, Size};
use crate::widgets::segment::Segments;
use crate::widgets::{at, font};
use anyplay_stream::{
    MAX_SRT_LATENCY_MS, Passphrase, Protocol, RtspTransport, SrtMode, StreamError, StreamSpec,
};
use egui::{
    Align2, Area, CornerRadius, Frame, Key, Margin, Modifiers, Order, PointerButton, Pos2, Rect,
    Sense, Stroke, TextEdit, Ui, pos2, vec2,
};
use std::fmt;

/// The form of the panel. `Debug` shows no text the operator typed: the URL can hold a password.
#[derive(Clone, Default)]
pub struct StreamForm {
    pub open: bool,
    url: String,
    /// `None` keeps what the URL says.
    srt_mode: Option<SrtMode>,
    rtsp_transport: Option<RtspTransport>,
    rtmp_listen: Option<bool>,
    latency: String,
    stream_id: String,
    passphrase: Secret,
    error: Option<String>,
}

impl StreamForm {
    pub fn passphrase_is_empty(&self) -> bool {
        self.passphrase.0.is_empty()
    }

    /// The spec the form gives: the URL, then each choice the operator made in the panel.
    fn spec(&self) -> Result<StreamSpec, StreamError> {
        let mut spec = StreamSpec::parse(&self.url)?;
        match spec.protocol {
            Protocol::Srt => {
                if let Some(mode) = self.srt_mode {
                    if mode == SrtMode::Caller && spec.host == "0.0.0.0" {
                        return Err(StreamError::NoHost);
                    }
                    spec.srt_mode = mode;
                }
                let latency = self.latency.trim();
                if !latency.is_empty() {
                    spec.srt_latency_ms = latency
                        .parse()
                        .ok()
                        .filter(|ms| *ms <= MAX_SRT_LATENCY_MS)
                        .ok_or(StreamError::BadValue {
                            key: labels::LATENCY.into(),
                        })?;
                }
                let id = self.stream_id.trim();
                if !id.is_empty() {
                    spec.srt_stream_id = Some(id.to_owned());
                }
                if !self.passphrase.0.is_empty() {
                    spec.srt_passphrase = Some(
                        Passphrase::new(self.passphrase.0.clone())
                            .ok_or(StreamError::BadPassphrase)?,
                    );
                }
            }
            Protocol::Rtsp => {
                if let Some(t) = self.rtsp_transport {
                    spec.rtsp_transport = t;
                }
            }
            Protocol::Rtmp | Protocol::Rtmps => {
                if let Some(listen) = self.rtmp_listen {
                    if listen && spec.protocol == Protocol::Rtmps {
                        return Err(StreamError::BadValue {
                            key: labels::LISTEN.into(),
                        });
                    }
                    spec.listen = listen;
                }
            }
        }
        Ok(spec)
    }

    /// The protocol the URL starts with, so the choices show while the rest is typed.
    fn protocol(&self) -> Option<Protocol> {
        let scheme = self.url.trim().split_once("://")?.0.to_ascii_lowercase();
        [
            Protocol::Srt,
            Protocol::Rtsp,
            Protocol::Rtmp,
            Protocol::Rtmps,
        ]
        .into_iter()
        .find(|p| p.scheme() == scheme)
    }

    /// Fills the URL, as a press on a RECENT row does. The choices follow the new URL.
    pub fn use_url(&mut self, url: String) {
        self.url = url;
        self.srt_mode = None;
        self.rtsp_transport = None;
        self.rtmp_listen = None;
        // The fields win over the URL, so text from the last stream would go to this one.
        self.latency.clear();
        self.stream_id.clear();
        self.passphrase = Secret::default();
        self.error = None;
    }
}

impl fmt::Debug for StreamForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(std::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}

/// Typed passphrase text. Zeroed on drop, as `Passphrase` is.
#[derive(Clone, Default)]
struct Secret(String);

impl Drop for Secret {
    fn drop(&mut self) {
        let len = self.0.len();
        self.0.clear();
        self.0.extend(std::iter::repeat_n('\0', len));
        self.0.clear();
    }
}

/// The panel's text for each reason. None of them repeats a value from the URL.
pub fn reason(error: &StreamError) -> String {
    match error {
        StreamError::Empty => labels::STREAM_ERR_EMPTY.into(),
        StreamError::NoProtocol | StreamError::Protocol(_) => labels::STREAM_ERR_PROTOCOL.into(),
        StreamError::NoHost => labels::STREAM_ERR_HOST.into(),
        StreamError::NoPort => labels::STREAM_ERR_PORT.into(),
        StreamError::BadPort => labels::STREAM_ERR_BAD_PORT.into(),
        StreamError::NoPath => labels::STREAM_ERR_PATH.into(),
        StreamError::BadPassphrase => labels::STREAM_ERR_PASSPHRASE.into(),
        StreamError::BadValue { key } => {
            labels::STREAM_ERR_VALUE.replace("{key}", &key.to_ascii_uppercase())
        }
        StreamError::Repeated(key) => {
            labels::STREAM_ERR_REPEATED.replace("{key}", &key.to_ascii_uppercase())
        }
    }
}

/// Draws the panel under `anchor` (the OPEN button) when it is open.
pub fn show(ui: &mut Ui, cx: &mut Cx, anchor: Rect) {
    let ctx = ui.ctx().clone();
    let shown = egui::Id::NULL.with("stream_panel_shown");
    if !cx.view.stream_form.open {
        ctx.data_mut(|d| d.remove::<()>(shown));
        return;
    }
    // The URL field takes the keyboard on the first frame the panel shows.
    let first = ctx.data_mut(|d| {
        let first = d.get_temp::<()>(shown).is_none();
        d.insert_temp(shown, ());
        first
    });
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        close(cx);
        return;
    }
    let area = Area::new(ui.scope_id().with("stream_panel"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(anchor.left(), anchor.bottom() + theme::SPACE_2))
        .pivot(Align2::LEFT_TOP)
        .constrain(false)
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
                    rows(ui, cx, inner, first);
                })
                .response
                .rect
        });
    let keep = [anchor, area.inner];
    let pressed_outside = ctx.input(|i| {
        i.pointer.button_pressed(PointerButton::Primary)
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !keep.iter().any(|r| r.contains(p)))
    });
    if pressed_outside {
        close(cx);
    }
}

fn close(cx: &mut Cx) {
    let form = &mut cx.view.stream_form;
    form.open = false;
    form.passphrase = Secret::default();
    form.error = None;
}

fn rows(ui: &mut Ui, cx: &mut Cx, width: f32, focus_url: bool) {
    let form = &mut cx.view.stream_form;
    let name_col = name_width(ui);
    row(ui, width, name_col, labels::URL, |ui, w| {
        let before = form.url.clone();
        let field = ui.add_sized(vec2(w, theme::CONTROL_H), text_field(&mut form.url));
        if focus_url {
            field.request_focus();
        }
        if form.url != before {
            form.error = None;
        }
    });
    // The URL's own choices, so the segments show what will open.
    let parsed = StreamSpec::parse(&form.url).ok();
    match form.protocol() {
        Some(Protocol::Srt) => {
            let mode = form
                .srt_mode
                .or(parsed.as_ref().map(|s| s.srt_mode))
                .unwrap_or(SrtMode::Caller);
            let names = [labels::CALLER, labels::LISTENER];
            if let Some(i) = segment_row(ui, width, name_col, labels::STREAM, &names, mode as usize)
            {
                form.srt_mode = Some([SrtMode::Caller, SrtMode::Listener][i]);
            }
            row(ui, width, name_col, labels::LATENCY, |ui, w| {
                let hint = parsed
                    .as_ref()
                    .map(|s| format!("{} {}", s.srt_latency_ms, labels::MS))
                    .unwrap_or_default();
                ui.add_sized(
                    vec2(w, theme::CONTROL_H),
                    text_field(&mut form.latency).hint_text(hint),
                );
            });
            row(ui, width, name_col, labels::STREAM_ID, |ui, w| {
                ui.add_sized(vec2(w, theme::CONTROL_H), text_field(&mut form.stream_id));
            });
            row(ui, width, name_col, labels::PASSPHRASE, |ui, w| {
                ui.add_sized(
                    vec2(w, theme::CONTROL_H),
                    text_field(&mut form.passphrase.0).password(true),
                );
            });
        }
        Some(Protocol::Rtsp) => {
            let t = form
                .rtsp_transport
                .or(parsed.as_ref().map(|s| s.rtsp_transport))
                .unwrap_or(RtspTransport::Tcp);
            let names = [labels::TCP, labels::UDP];
            let chosen = (t == RtspTransport::Udp) as usize;
            if let Some(i) = segment_row(ui, width, name_col, labels::TRANSPORT, &names, chosen) {
                form.rtsp_transport = Some([RtspTransport::Tcp, RtspTransport::Udp][i]);
            }
        }
        Some(Protocol::Rtmp | Protocol::Rtmps) => {
            let listen = form
                .rtmp_listen
                .or(parsed.as_ref().map(|s| s.listen))
                .unwrap_or(false);
            let names = [labels::PULL, labels::LISTEN];
            if let Some(i) =
                segment_row(ui, width, name_col, labels::STREAM, &names, listen as usize)
            {
                form.rtmp_listen = Some(i == 1);
            }
        }
        None => url_forms(ui, width, name_col),
    }

    let recent = &cx.vm.recent_streams;
    if !recent.is_empty() {
        caption(ui, width, labels::RECENT);
        for url in recent {
            let (rect, _) = ui.allocate_exact_size(
                vec2(width, theme::CONTROL_H + theme::SPACE_2),
                Sense::hover(),
            );
            let button = Rect::from_min_size(rect.min, vec2(width, theme::CONTROL_H));
            if at(ui, button, |ui| {
                Button::new(url)
                    .size(Size::Compact)
                    .width(width)
                    .elide(Elide::Middle)
                    .show(ui)
                    .pressed
            }) {
                cx.view.stream_form.use_url(url.clone());
            }
        }
    }

    let form = &mut cx.view.stream_form;
    ui.add_space(theme::SPACE_4);
    if let Some(error) = &form.error {
        let mut job = egui::text::LayoutJob::single_section(
            error.clone(),
            egui::TextFormat::simple(font(&theme::BODY), theme::now().status_error),
        );
        job.wrap.max_width = width;
        let galley = ui.painter().layout_job(job);
        let (rect, _) = ui.allocate_exact_size(
            vec2(width, galley.size().y + theme::SPACE_3),
            Sense::hover(),
        );
        ui.painter()
            .galley(rect.min, galley, theme::now().status_error);
    }
    let (rect, _) = ui.allocate_exact_size(vec2(width, theme::CONTROL_H), Sense::hover());
    let w = crate::widgets::button::compact_width(ui, labels::OPEN_STREAM);
    let submit = Rect::from_min_size(
        pos2(rect.right() - w, rect.top()),
        vec2(w, theme::CONTROL_H),
    );
    let pressed = at(ui, submit, |ui| {
        Button::new(labels::OPEN_STREAM)
            .size(Size::Compact)
            .width(w)
            .show(ui)
            .pressed
    });
    let entered = !form.url.is_empty() && ui.input(|i| i.key_pressed(Key::Enter));
    if pressed || entered {
        match form.spec() {
            Ok(spec) => {
                let url = spec.recent_url();
                cx.actions.push(Action::OpenStream(spec));
                close(cx);
                cx.view.stream_form.use_url(url);
            }
            Err(e) => form.error = Some(reason(&e)),
        }
    }
}

fn caption(ui: &mut Ui, width: f32, text: &str) {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        font(&theme::LABEL),
        theme::now().text_muted,
    );
    let (rect, _) = ui.allocate_exact_size(
        vec2(width, galley.size().y + theme::SPACE_4),
        Sense::hover(),
    );
    ui.painter().galley(
        pos2(rect.left(), rect.top() + theme::SPACE_3),
        galley,
        theme::now().text_muted,
    );
}

/// The names of the rows that can show, so every control starts at one x.
const ROW_NAMES: [&str; 6] = [
    labels::URL,
    labels::STREAM,
    labels::LATENCY,
    labels::STREAM_ID,
    labels::PASSPHRASE,
    labels::TRANSPORT,
];

/// The width of the name column: the widest name and a gap.
fn name_width(ui: &Ui) -> f32 {
    ROW_NAMES
        .iter()
        .map(|n| {
            ui.painter()
                .layout_no_wrap((*n).to_owned(), font(&theme::SEGMENT), theme::now().text)
                .size()
                .x
        })
        .fold(0.0, f32::max)
        + theme::SPACE_6
}

/// A one-line field with its text centered on the height, as the FIND field has it.
fn text_field(text: &mut String) -> TextEdit<'_> {
    TextEdit::singleline(text)
        .font(font(&theme::DATA))
        .align(egui::Align2::LEFT_CENTER)
}

/// One row: the name at the left, the control in the column after the names, a divider under.
fn row(ui: &mut Ui, width: f32, names: f32, name: &str, control: impl FnOnce(&mut Ui, f32)) {
    let height = theme::CONTROL_H + 2.0 * theme::SPACE_4;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let galley =
        ui.painter()
            .layout_no_wrap(name.to_owned(), font(&theme::SEGMENT), theme::now().text);
    ui.painter().galley(
        pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        theme::now().text,
    );
    let w = width - names;
    let column = Rect::from_min_max(
        pos2(rect.left() + names, rect.top() + theme::SPACE_4),
        pos2(rect.right(), rect.bottom() - theme::SPACE_4),
    );
    at(ui, column, |ui| control(ui, w));
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(theme::STROKE, theme::now().edge_soft),
    );
}

/// The URLs the panel takes, shown while the URL names no protocol. Each line has the protocol
/// in the name column and the form in the control column, so it reads as part of the panel.
fn url_forms(ui: &mut Ui, width: f32, names: f32) {
    let lines: [(&str, &str, Option<&str>); 5] = [
        (labels::SRT, labels::URL_SRT, Some(labels::CALLER)),
        ("", labels::URL_SRT_LISTEN, Some(labels::LISTENER)),
        (labels::RTSP, labels::URL_RTSP, None),
        (labels::RTMP, labels::URL_RTMP, None),
        (labels::RTMPS, labels::URL_RTMPS, None),
    ];
    ui.add_space(theme::SPACE_4);
    let muted = theme::now().text_muted;
    for (name, form, tag) in lines {
        let url = ui
            .painter()
            .layout_no_wrap(form.to_owned(), font(&theme::DATA), muted);
        let (rect, _) =
            ui.allocate_exact_size(vec2(width, url.size().y + theme::SPACE_3), Sense::hover());
        let p = ui.painter();
        let y = rect.center().y;
        let g = p.layout_no_wrap(name.to_owned(), font(&theme::LABEL), muted);
        p.galley(pos2(rect.left(), y - g.size().y / 2.0), g, muted);
        p.galley(
            pos2(rect.left() + names, y - url.size().y / 2.0),
            url,
            muted,
        );
        if let Some(tag) = tag {
            let g = p.layout_no_wrap(tag.to_owned(), font(&theme::TAG), muted);
            p.galley(
                pos2(rect.right() - g.size().x, y - g.size().y / 2.0),
                g,
                muted,
            );
        }
    }
}

fn segment_row(
    ui: &mut Ui,
    width: f32,
    name_col: f32,
    name: &str,
    names: &[&str],
    chosen: usize,
) -> Option<usize> {
    let mut out = None;
    row(ui, width, name_col, name, |ui, w| {
        let each = [w / names.len() as f32; 2];
        out = Segments::new(ui.scope_id().with(name), names)
            .chosen(Some(chosen))
            .widths(&each[..names.len()])
            .show(ui);
    });
    out
}
