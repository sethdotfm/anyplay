mod common;

use anyplay_ui::model::*;
use anyplay_ui::panels::{fact_strip, tabs, timeline};
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui_kittest::{Harness, kittest::Queryable};

const SIZE: [f32; 2] = [1440.0, 900.0];

fn row(name: &'static str, value: &str) -> Row {
    Row::new(name, Field::Measured(value.into()))
}

/// An SRT caller as `app` fills the model.
fn srt() -> ViewModel {
    let mut vm = testing::live();
    vm.top_bar.name = "srt://10.0.0.2:9000".into();
    vm.stream = Some(StreamView {
        url: "srt://10.0.0.2:9000".into(),
        status: StreamStatus::Playing,
    });
    vm.tabs.file.rows = vec![
        row(labels::PROTOCOL, labels::SRT),
        row(labels::REMOTE_ADDRESS, "10.0.0.2:9000"),
        row(labels::BIT_RATE, "6.2 Mb/s"),
        row(labels::ROUND_TRIP, "12 ms"),
        row(labels::PACKET_LOSS, "3"),
        row(labels::RETRANSMITTED, "5"),
    ];
    vm.fact_strip.cells.push(FactCell {
        id: FactId::BitRate,
        value: FactValue::Text("6.2 Mb/s".into()),
        tags: vec![FactTag::new(labels::SRT), FactTag::new(labels::LOSS)],
    });
    vm
}

#[test]
fn stream_facts_show_in_the_file_tab() {
    let mut h: Harness<Panel> = harness(srt(), SIZE, |r| r.tabs, tabs::show);
    h.state_mut().view.tab = Tab::File;
    h.run();
    h.run();
    assert_eq!(h.state().view.tab, Tab::File, "FILE closed for a stream");
    let painted = texts(&h);
    for want in [
        labels::PROTOCOL,
        labels::SRT,
        labels::REMOTE_ADDRESS,
        "10.0.0.2:9000",
        labels::ROUND_TRIP,
        "12 ms",
        labels::PACKET_LOSS,
        labels::RETRANSMITTED,
    ] {
        assert!(
            painted.iter().any(|t| t == want),
            "{want} not drawn: {painted:?}"
        );
    }

    // A camera still has no FILE body.
    let mut h: Harness<Panel> = harness(testing::live(), SIZE, |r| r.tabs, tabs::show);
    h.state_mut().view.tab = Tab::File;
    h.run();
    assert_eq!(h.state().view.tab, Tab::Video);
}

#[test]
fn fact_strip_shows_stream_bit_rate_and_loss() {
    let mut h: Harness<Panel> = harness(srt(), SIZE, |r| r.fact_strip, fact_strip::show);
    h.run();
    assert!(texts(&h).iter().any(|t| t == "6.2 Mb/s"));
    assert_eq!(text_color(&h, labels::SRT), Some(theme::TEXT_MUTED));
    // LOSS is a caution: yellow, with its word.
    assert_eq!(text_color(&h, labels::LOSS), Some(theme::STATUS_WARN));
}

#[test]
fn live_bar_says_where_the_stream_is() {
    let cases = [
        (
            StreamStatus::Connecting,
            labels::CONNECTING.to_owned(),
            theme::TEXT_MUTED,
        ),
        (
            StreamStatus::WaitingForSender,
            labels::WAITING_FOR_SENDER.to_owned(),
            theme::TEXT_MUTED,
        ),
        (
            StreamStatus::NoSignal { next_try_s: 4 },
            labels::next_try_in(4),
            theme::STATUS_ERROR,
        ),
    ];
    for (status, word, color) in cases {
        let mut vm = srt();
        vm.stream.as_mut().unwrap().status = status;
        let mut h: Harness<Panel> = harness(vm, SIZE, |r| r.timeline, timeline::show);
        h.run();
        assert_eq!(text_color(&h, &word), Some(color), "{word}");
        assert!(texts(&h).iter().any(|t| t == "srt://10.0.0.2:9000"));
        // A stream has no camera selectors.
        assert!(h.query_by_label(labels::VIDEO_IN).is_none());
    }
}
