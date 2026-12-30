mod common;

use anyplay_stream::{Protocol, RtspTransport, SrtMode};
use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::top_bar;
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};

const SIZE: [f32; 2] = [1440.0, 900.0];
const PASS: &str = "correcthorsebattery";

fn bar<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    harness(vm, SIZE, |r| r.top_bar, top_bar::show)
}

/// OPEN, then OPEN STREAM in its menu.
fn open_panel(h: &mut Harness<'_, Panel>) {
    h.run();
    h.get_by_label(labels::OPEN).click();
    h.run();
    h.get_by_label(labels::OPEN_STREAM).click();
    h.run();
    h.run();
}

/// The text fields top to bottom: URL first.
fn field(h: &Harness<'_, Panel>, n: usize) -> egui::Rect {
    let mut all: Vec<_> = h
        .query_all_by_role(Role::TextInput)
        .map(|f| f.rect())
        .collect();
    all.sort_by(|a, b| a.top().total_cmp(&b.top()));
    all[n]
}

fn type_into(h: &mut Harness<'_, Panel>, n: usize, text: &str) {
    let at = field(h, n).center();
    h.hover_at(at);
    h.run();
    h.drag_at(at);
    h.run();
    h.drop_at(at);
    h.run();
    let node = h
        .query_all_by_role(Role::TextInput)
        .find(|f| f.rect().center() == at)
        .unwrap();
    node.type_text(text);
    h.run();
    h.run();
}

/// The panel's own OPEN STREAM button; the menu has closed by then.
fn submit(h: &mut Harness<'_, Panel>) {
    h.get_by_label(labels::OPEN_STREAM).click();
    h.run();
    h.run();
}

fn opened(h: &Harness<'_, Panel>) -> Vec<anyplay_stream::StreamSpec> {
    h.state()
        .actions
        .iter()
        .filter_map(|a| match a {
            Action::OpenStream(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn open_stream_panel_focuses_a_wide_url_field() {
    let mut h = bar(testing::empty());
    open_panel(&mut h);
    let url = h
        .query_all_by_role(Role::TextInput)
        .next()
        .expect("the URL field");
    assert!(url.is_focused(), "the URL field has the keyboard");
    let field = url.rect();
    let submit = h.get_by_label(labels::OPEN_STREAM).rect();
    assert!(
        field.width() > theme::SETTINGS_CONTROL_WIDTH,
        "the URL field is wider than a settings control: {field:?}"
    );
    assert!(
        submit.width() < field.width() / 2.0,
        "OPEN STREAM is its own width, not the panel's: {submit:?}"
    );
    assert!(
        (submit.right() - field.right()).abs() < 1.0,
        "OPEN STREAM sits at the right"
    );
}

#[test]
fn open_menu_lists_open_stream() {
    let mut h = bar(testing::empty());
    open_panel(&mut h);
    assert!(h.state().view.stream_form.open);
    assert!(texts(&h).iter().any(|t| t == labels::URL));
}

#[test]
fn open_stream_panel_masks_the_passphrase() {
    let mut h = bar(testing::empty());
    open_panel(&mut h);
    type_into(&mut h, 0, "srt://127.0.0.1:9000");
    // URL, LATENCY, STREAM ID, then PASSPHRASE as a password field.
    assert_eq!(h.query_all_by_role(Role::TextInput).count(), 3);
    let at = h.get_by_role(Role::PasswordInput).rect().center();
    h.hover_at(at);
    h.run();
    h.drag_at(at);
    h.run();
    h.drop_at(at);
    h.run();
    h.get_by_role(Role::PasswordInput).type_text(PASS);
    h.run();
    h.run();

    let painted = texts(&h).join("\n");
    assert!(!painted.contains(PASS), "passphrase painted: {painted}");
    assert!(painted.contains('•'), "no mask painted: {painted}");
    let fields = h.query_all_by_role(Role::TextInput);
    for node in fields.chain(h.query_all_by_role(Role::PasswordInput)) {
        let value = node.value().unwrap_or_default();
        assert!(
            !value.contains(PASS),
            "passphrase in the accessibility tree"
        );
    }
    let debug = format!("{:?}", h.state().view);
    assert!(!debug.contains(PASS), "passphrase in Debug: {debug}");

    submit(&mut h);
    let specs = opened(&h);
    assert_eq!(specs.len(), 1, "{:?}", h.state().actions);
    let spec = &specs[0];
    assert_eq!(spec.protocol, Protocol::Srt);
    assert_eq!(spec.srt_passphrase.as_ref().map(|p| p.expose()), Some(PASS));
    assert!(!format!("{:?}", h.state().actions).contains(PASS));
    // The panel closes and forgets the passphrase.
    assert!(!h.state().view.stream_form.open);
    assert!(h.state().view.stream_form.passphrase_is_empty());
}

#[test]
fn open_stream_panel_sends_the_chosen_modes() {
    let mut h = bar(testing::empty());
    open_panel(&mut h);
    type_into(&mut h, 0, "rtsp://10.0.0.2/live");
    assert_eq!(h.query_all_by_role(Role::TextInput).count(), 1);
    h.get_by_label(labels::UDP).click();
    h.run();
    submit(&mut h);
    let specs = opened(&h);
    assert_eq!(specs[0].rtsp_transport, RtspTransport::Udp);

    let mut h = bar(testing::empty());
    open_panel(&mut h);
    type_into(&mut h, 0, "srt://10.0.0.2:9000");
    h.get_by_label(labels::LISTENER).click();
    h.run();
    type_into(&mut h, 1, "250");
    type_into(&mut h, 2, "cam1");
    submit(&mut h);
    let spec = &opened(&h)[0];
    assert_eq!(spec.srt_mode, SrtMode::Listener);
    assert_eq!(spec.srt_latency_ms, 250);
    assert_eq!(spec.srt_stream_id.as_deref(), Some("cam1"));
}

#[test]
fn open_stream_panel_shows_the_reason_and_stays_open() {
    let mut h = bar(testing::empty());
    open_panel(&mut h);
    type_into(&mut h, 0, "http://example.com/a");
    submit(&mut h);
    assert!(opened(&h).is_empty());
    assert!(h.state().view.stream_form.open);
    let (_, rect) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::STREAM_ERR_PROTOCOL)
        .expect("reason drawn");
    assert!(rect.width() > 0.0);
    let _ = theme::STATUS_ERROR;
}

#[test]
fn open_stream_panel_lists_recent_urls() {
    let mut vm = testing::empty();
    vm.recent_streams = vec!["rtmp://10.0.0.5/live/cam".into()];
    let mut h = bar(vm);
    open_panel(&mut h);
    assert!(texts(&h).iter().any(|t| t == labels::RECENT));
    h.get_by_label("rtmp://10.0.0.5/live/cam").click();
    h.run();
    h.run();
    submit(&mut h);
    let spec = &opened(&h)[0];
    assert_eq!(spec.protocol, Protocol::Rtmp);
    assert_eq!(spec.host, "10.0.0.5");
}

#[test]
fn open_stream_panel_lists_the_url_forms_until_a_protocol_is_typed() {
    let mut h = bar(testing::empty());
    open_panel(&mut h);
    let forms = [
        labels::URL_SRT,
        labels::URL_SRT_LISTEN,
        labels::URL_RTSP,
        labels::URL_RTMP,
        labels::URL_RTMPS,
    ];
    let painted = texts(&h);
    for form in forms {
        assert!(painted.iter().any(|t| t == form), "{form} not listed");
    }
    // The forms start at the URL field's left edge, under it.
    let url = field(&h, 0);
    let (_, srt) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == labels::URL_SRT)
        .unwrap();
    assert!((srt.left() - url.left()).abs() <= 6.0, "{srt:?} {url:?}");
    assert!(srt.top() > url.bottom());
    // Once the URL names a protocol, its own rows take their place.
    type_into(&mut h, 0, "rtsp://10.0.0.2/live");
    let painted = texts(&h);
    assert!(!painted.iter().any(|t| t == labels::URL_RTSP));
}

#[test]
fn open_stream_panel_fields_share_one_column() {
    let mut h = bar(testing::empty());
    open_panel(&mut h);
    type_into(&mut h, 0, "srt://10.0.0.2:9000");
    let mut lefts: Vec<f32> = h
        .query_all_by_role(Role::TextInput)
        .chain(h.query_all_by_role(Role::PasswordInput))
        .map(|f| f.rect().left())
        .collect();
    lefts.push(h.get_by_label(labels::CALLER).rect().left());
    assert_eq!(
        lefts.len(),
        5,
        "URL, LATENCY, STREAM ID, PASSPHRASE, CALLER"
    );
    for l in &lefts {
        assert!((l - lefts[0]).abs() < 1.5, "{lefts:?}");
    }
    let rights: Vec<f32> = h
        .query_all_by_role(Role::TextInput)
        .chain(h.query_all_by_role(Role::PasswordInput))
        .map(|f| f.rect().right())
        .collect();
    for r in &rights {
        assert!((r - rights[0]).abs() < 1.5, "{rights:?}");
    }
}

#[test]
fn open_stream_panel_text_sits_mid_field() {
    let mut h = bar(testing::empty());
    open_panel(&mut h);
    type_into(&mut h, 0, "rtmp://10.0.0.5/live/cam");
    let url = field(&h, 0);
    let (_, text) = text_rects(&h)
        .into_iter()
        .find(|(t, _)| t == "rtmp://10.0.0.5/live/cam")
        .expect("typed URL painted");
    assert!(
        (text.center().y - url.center().y).abs() <= 2.0,
        "{text:?} in {url:?}"
    );
}

/// LATENCY and STREAM ID belong to the stream they were typed for.
#[test]
fn a_recent_url_does_not_take_the_choices_of_the_last_stream() {
    const OTHER: &str = "srt://10.0.0.9:9000";
    let mut vm = testing::empty();
    vm.recent_streams = vec![OTHER.into()];
    let mut h = bar(vm);
    open_panel(&mut h);
    type_into(&mut h, 0, "srt://10.0.0.2:9000");
    type_into(&mut h, 1, "250");
    type_into(&mut h, 2, "cam1");
    submit(&mut h);

    open_panel(&mut h);
    h.get_by_label(OTHER).click();
    h.run();
    h.run();
    submit(&mut h);
    let spec = &opened(&h)[1];
    assert_eq!(spec.host, "10.0.0.9");
    assert_eq!(spec.srt_stream_id, None);
    assert_eq!(spec.srt_latency_ms, anyplay_stream::DEFAULT_SRT_LATENCY_MS);
}

/// A recent URL can be long: a path of several parts, or a query that signs it.
#[test]
fn a_long_recent_url_stays_in_the_window() {
    let mut vm = testing::normal_file();
    let long = format!(
        "rtsp://camera.example:8554/live/{}",
        "program-output/".repeat(16)
    );
    vm.recent_streams = vec![long];
    let mut h = bar(vm);
    open_panel(&mut h);
    let right = h
        .query_all_by_role(Role::Button)
        .map(|b| b.rect().right())
        .fold(0.0, f32::max);
    assert!(
        right <= SIZE[0],
        "a button ends at {right} in a window of {}",
        SIZE[0]
    );
}
