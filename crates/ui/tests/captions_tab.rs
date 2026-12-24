//! The CAPTIONS tab (SPEC 7.19): the list, follow and hand scroll, press to seek, and the states
//! with no list.

mod common;

use anyplay_ui::action::Action;
use anyplay_ui::model::*;
use anyplay_ui::panels::captions_tab::seek_time;
use anyplay_ui::panels::tabs;
use anyplay_ui::panels::timeline::frame_timecode_at;
use anyplay_ui::shell::{Regions, Scrub};
use anyplay_ui::{labels, testing, theme};
use common::*;
use egui::{Rect, vec2};
use egui_kittest::{Harness, kittest::Queryable};

const WINDOW: [f32; 2] = [1280.0, 720.0];

/// One cue every 2 s, on screen for 1.5 s.
fn cues(n: usize) -> Vec<Cue> {
    (0..n)
        .map(|i| Cue {
            start: i as f64 * 2.0,
            end: i as f64 * 2.0 + 1.5,
            text: format!("cue {i}"),
        })
        .collect()
}

fn vm(list: CueList) -> ViewModel {
    let mut vm = testing::normal_file();
    vm.transport.duration = 100_000.0;
    // Frame 0 is on screen, so the file timecode starts at this.
    vm.transport.timecode = "01:00:00:00".into();
    vm.transport.frame_number = Some(0);
    vm.transport.position = 0.0;
    vm.transport.playing = false;
    vm.tabs.captions = list;
    vm.tabs.video.captions.enabled = true;
    vm
}

fn open<'a>(vm: ViewModel) -> Harness<'a, Panel> {
    let mut h = harness(vm, WINDOW, |r| r.tabs, tabs::show);
    h.state_mut().view.tab = Tab::Captions;
    h.run();
    h
}

fn ready(cues: Vec<Cue>) -> CueList {
    CueList::Ready(Cues::new(cues))
}

fn at(h: &mut Harness<'_, Panel>, position: f64) {
    h.state_mut().vm.transport.position = position;
    // The glide takes a few frames to settle.
    h.run_steps(20);
}

fn list_rect(h: &Harness<'_, Panel>) -> Rect {
    tabs::content(Regions::of(h.ctx.content_rect()).tabs)
}

fn painted(h: &Harness<'_, Panel>, text: &str) -> Option<Rect> {
    let list = list_rect(h);
    text_rects(h)
        .into_iter()
        .find(|(t, r)| t == text && list.intersects(*r))
        .map(|(_, r)| r)
}

/// How far down the list the text of cue `i` sits.
fn depth(h: &Harness<'_, Panel>, i: usize) -> f32 {
    let name = format!("cue {i}");
    painted(h, &name)
        .unwrap_or_else(|| panic!("{name} is not in view"))
        .top()
        - list_rect(h).top()
}

fn marked(h: &Harness<'_, Panel>, i: usize) -> bool {
    text_color(h, &format!("cue {i}")) == Some(theme::now().text_on_latch)
}

fn steady(h: &Harness<'_, Panel>, i: usize) {
    let want = list_rect(h).height() / 3.0;
    let got = depth(h, i);
    // The text starts a little under the top of its row.
    assert!(
        got >= want - 1.0 && got - want < 2.0 * theme::SPACE_4,
        "cue {i} at {got}, steady place {want}"
    );
}

fn wheel(h: &mut Harness<'_, Panel>, dy: f32) {
    let at = list_rect(h).center();
    h.hover_at(at);
    h.run();
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, dy),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(30);
}

fn row_label(h: &Harness<'_, Panel>, i: usize, start: f64) -> String {
    let t = &h.state().vm.transport;
    format!("{} cue {i}", frame_timecode_at(t, seek_time(start, t)))
}

#[test]
fn captions_tab_lists_each_cue_with_timecode_and_line_breaks() {
    let mut list = cues(3);
    list[1].text = "first line\nsecond line".into();
    let h = open(vm(ready(list)));
    let text = painted(&h, "first line\nsecond line").expect("both lines, kept apart");
    let time = painted(&h, "02:00").expect("seconds and frames of cue 1");
    assert!(time.right() < text.left(), "time at the left");
    // The full timecode takes no room in the row.
    let t = &h.state().vm.transport;
    assert!(painted(&h, &frame_timecode_at(t, seek_time(2.0, t))).is_none());
    // Two lines are taller than one, and no row covers the next.
    let below = painted(&h, "cue 2").unwrap();
    assert!(text.height() > below.height() * 1.5);
    assert!(text.bottom() < below.top());
}

#[test]
fn captions_tab_rail_shows_seconds_and_frames_under_a_minute_mark() {
    let mut list = cues(3);
    list[2].start = 65.0;
    list[2].end = 66.0;
    let h = open(vm(ready(list)));
    let shown = texts(&h);
    for want in ["00:00", "02:00", "05:00", "01:00:00:00", "01:01:00:00"] {
        assert!(shown.iter().any(|t| t == want), "{want}: {shown:?}");
    }
    // One mark for each minute, above its first cue.
    // The first mark, and the same one parked over it.
    assert_eq!(shown.iter().filter(|t| *t == "01:00:00:00").count(), 2);
    let mark = painted(&h, "01:01:00:00").unwrap();
    assert!(painted(&h, "cue 1").unwrap().bottom() < mark.top());
    assert!(mark.bottom() < painted(&h, "cue 2").unwrap().top());
    let text = painted(&h, "cue 1").unwrap();
    assert!(
        text.left() - list_rect(&h).left() < 100.0,
        "the rail leaves the text its room"
    );
}

#[test]
fn captions_tab_pins_the_minute_of_the_top_row() {
    let mut h = open(vm(ready(cues(100))));
    let pinned = |h: &Harness<'_, Panel>| {
        let top = list_rect(h).top();
        text_rects(h)
            .into_iter()
            .find(|(t, r)| t.len() == 11 && t.starts_with("01:") && r.top() < top + 16.0)
            .map(|(t, _)| t)
    };
    assert_eq!(pinned(&h).as_deref(), Some("01:00:00:00"));
    // Cue 60 starts at 2:00, and it sits a third of the way down.
    at(&mut h, 150.0);
    assert_eq!(pinned(&h).as_deref(), Some("01:02:00:00"));
}

#[test]
fn captions_tab_press_seeks_to_the_first_frame_of_the_cue() {
    let mut list = cues(3);
    list[1].start = 0.5;
    let mut h = open(vm(ready(list)));
    h.get_by_label(&row_label(&h, 1, 0.5)).click();
    h.run();
    // 0.5 s is half way into frame 12 at 25 fps: frame 13 is the first that shows the cue.
    let [Action::SeekTo(t)] = h.state().actions[..] else {
        panic!("{:?}", h.state().actions);
    };
    assert!((t - 0.52).abs() < 1e-9, "{t}");
}

#[test]
fn captions_tab_press_marks_that_cue_at_29_97() {
    let fps = 30000.0 / 1001.0;
    // Times as a Matroska file keeps them, in milliseconds, some on a frame start and some not.
    let starts = [0.5, 1.001, 2.002, 10.01, 3600.597];
    let list: Vec<Cue> = starts
        .iter()
        .enumerate()
        .map(|(i, &start)| Cue {
            start,
            end: start + 0.4,
            text: format!("cue {i}"),
        })
        .collect();
    let mut v = vm(ready(list));
    v.transport.frame_rate = Some(fps);
    let mut h = open(v);
    for (i, start) in starts.into_iter().enumerate() {
        let go = seek_time(start, &h.state().vm.transport);
        assert!(
            go >= start - 0.002 && go < start + 1.0 / fps,
            "{start} {go}"
        );
        at(&mut h, go);
        assert!(marked(&h, i), "cue {i} at {go}");
    }
}

#[test]
fn captions_tab_marks_only_what_is_on_screen_and_holds_its_place_between() {
    let mut h = open(vm(ready(cues(40))));
    at(&mut h, 20.5);
    assert!(marked(&h, 10) && !marked(&h, 9) && !marked(&h, 11));
    steady(&h, 10);
    let held = depth(&h, 10);
    // Between cue 10 and cue 11 nothing is on screen: no mark, and no move.
    at(&mut h, 21.7);
    assert!(!marked(&h, 10) && !marked(&h, 11));
    assert!((depth(&h, 10) - held).abs() < 0.5);
}

#[test]
fn captions_tab_follows_during_play_and_glides() {
    let mut h = open(vm(ready(cues(40))));
    h.state_mut().vm.transport.playing = true;
    at(&mut h, 30.0);
    steady(&h, 15);
    let before = depth(&h, 16);
    h.state_mut().vm.transport.position = 32.0;
    h.step();
    let during = depth(&h, 16);
    h.run_steps(60);
    let after = depth(&h, 16);
    steady(&h, 16);
    assert!(
        after < during && during < before,
        "it moves over frames: {before} {during} {after}"
    );
    assert!(marked(&h, 16));
}

#[test]
fn captions_tab_jumps_over_a_long_seek() {
    let mut h = open(vm(ready(cues(500))));
    h.state_mut().vm.transport.position = 700.0;
    h.step();
    h.step();
    steady(&h, 350);
}

#[test]
fn captions_tab_hand_scroll_stops_following_until_play() {
    let mut h = open(vm(ready(cues(100))));
    at(&mut h, 60.0);
    steady(&h, 30);
    wheel(&mut h, -30.0);
    let scrolled = depth(&h, 30);
    assert!(scrolled < list_rect(&h).height() / 3.0 - 15.0, "{scrolled}");
    // A seek while paused does not take the list back.
    at(&mut h, 64.0);
    assert!((depth(&h, 30) - scrolled).abs() < 0.5);
    h.state_mut().vm.transport.playing = true;
    h.run_steps(20);
    steady(&h, 32);
}

#[test]
fn captions_tab_press_on_a_cue_follows_again() {
    let mut h = open(vm(ready(cues(100))));
    at(&mut h, 60.0);
    wheel(&mut h, -30.0);
    h.get_by_label(&row_label(&h, 34, 68.0)).click();
    h.run_steps(10);
    assert_eq!(h.state().actions, [Action::SeekTo(68.0)]);
    at(&mut h, 68.0);
    steady(&h, 34);
}

#[test]
fn captions_tab_new_track_and_reopened_tab_follow_again() {
    let mut h = open(vm(ready(cues(100))));
    at(&mut h, 60.0);
    wheel(&mut h, -30.0);
    h.state_mut().vm.tabs.captions = ready(cues(100));
    h.run();
    steady(&h, 30);
    wheel(&mut h, -30.0);
    h.state_mut().view.tab = Tab::Audio;
    h.run();
    h.state_mut().view.tab = Tab::Captions;
    h.run();
    steady(&h, 30);
}

#[test]
fn captions_tab_large_list_lays_out_only_the_rows_in_view() {
    let mut h = open(vm(ready(cues(20_000))));
    at(&mut h, 30_000.0);
    steady(&h, 15_000);
    assert!(marked(&h, 15_000));
    let rows = texts(&h).iter().filter(|t| t.starts_with("cue ")).count();
    assert!(rows > 3 && rows < 40, "{rows} rows laid out");
}

#[test]
fn captions_tab_settled_and_paused_asks_for_no_repaint() {
    let mut h = open(vm(ready(cues(100))));
    at(&mut h, 60.0);
    h.run_steps(5);
    h.step();
    assert!(!h.ctx.has_requested_repaint());
}

#[test]
fn captions_tab_rows_stay_inside_the_list_at_1280_by_720() {
    let mut list = cues(30);
    for c in &mut list {
        c.text = "A long caption line that has to wrap inside the right column, \
                  and then to wrap once more because it goes on and on.\n- Who?"
            .into();
    }
    let mut h = harness(vm(ready(list)), WINDOW, |r| r.tabs, tabs::show);
    // The narrowest column the window can have at this size.
    h.state_mut().view.tab = Tab::Captions;
    h.run();
    let area = list_rect(&h);
    let mut rows: Vec<Rect> = text_rects(&h)
        .into_iter()
        .filter(|(t, r)| t.starts_with("A long") && area.intersects(*r))
        .map(|(_, r)| r)
        .collect();
    assert!(rows.len() >= 2);
    rows.sort_by(|a, b| a.top().total_cmp(&b.top()));
    for r in &rows {
        assert!(
            r.left() >= area.left() && r.right() <= area.right(),
            "{r:?}"
        );
    }
    for pair in rows.windows(2) {
        assert!(pair[0].bottom() <= pair[1].top(), "{pair:?}");
    }
}

#[test]
fn captions_tab_states_with_no_list_say_why() {
    for (state, want) in [
        (CueList::NoCaptions, labels::NO_CAPTIONS),
        (CueList::Live, labels::NO_CAPTIONS_LIVE),
        (CueList::Bitmap, labels::BITMAP_CAPTIONS),
        (CueList::Embedded, labels::EMBEDDED_CAPTIONS),
        (CueList::NotSupported, labels::NOT_SUPPORTED),
        (CueList::Reading, labels::READING_CAPTIONS),
        (
            CueList::Failed("bad data".into()),
            labels::CANNOT_READ_CAPTIONS,
        ),
        (CueList::Empty, labels::NO_CUES),
    ] {
        let h = open(vm(state.clone()));
        assert!(painted(&h, want).is_some(), "{state:?}: {:?}", texts(&h));
    }
}

#[test]
fn captions_tab_buttons_read_or_open_a_caption_file() {
    for (state, button, action) in [
        (CueList::NotRead, labels::READ_CAPTIONS, Action::ReadCues),
        (
            CueList::NoCaptions,
            labels::OPEN_CAPTION_FILE,
            Action::OpenCaptionsDialog,
        ),
    ] {
        let mut h = open(vm(state));
        h.get_by_label(button).click();
        h.run();
        assert_eq!(h.state().actions, [action]);
    }
}

/// The player takes a moment to seek. The list must not jump back to the old cue meanwhile.
#[test]
fn captions_tab_press_after_a_scroll_stays_on_the_pressed_cue() {
    let mut h = open(vm(ready(cues(100))));
    at(&mut h, 20.0);
    for _ in 0..4 {
        wheel(&mut h, -120.0);
    }
    // Wholly in the list: the click lands on the middle of the row.
    let top = list_rect(&h).top() + theme::CONTROL_H;
    let i = (15..60)
        .find(|i| painted(&h, &format!("cue {i}")).is_some_and(|r| r.top() > top))
        .unwrap();
    let start = i as f64 * 2.0;
    h.get_by_label(&row_label(&h, i, start)).click();
    for _ in 0..6 {
        h.step();
        assert!(painted(&h, &format!("cue {i}")).is_some(), "cue {i} left");
    }
    at(&mut h, start);
    steady(&h, i);
}

/// Wrapped rows are taller than their estimate. A scroll up must not jump when they are measured.
#[test]
fn captions_tab_scroll_up_moves_wrapped_rows_only_by_the_wheel() {
    let mut list = cues(200);
    for (i, c) in list.iter_mut().enumerate() {
        c.text = format!("cue {i} {}", "goes on and on and wraps ".repeat(6));
    }
    let mut h = open(vm(ready(list)));
    at(&mut h, 200.0);
    let top_row = |h: &Harness<'_, Panel>| {
        let list = list_rect(h);
        text_rects(h)
            .into_iter()
            .filter(|(t, r)| t.starts_with("cue ") && r.top() >= list.top())
            .min_by(|a, b| a.1.top().total_cmp(&b.1.top()))
            .map(|(t, r)| (t, r.top()))
            .unwrap()
    };
    for _ in 0..40 {
        let (name, was) = top_row(&h);
        wheel(&mut h, 40.0);
        let now = text_rects(&h)
            .into_iter()
            .find(|(t, _)| *t == name)
            .map(|(_, r)| r.top())
            .expect("still in view");
        assert!((now - was - 40.0).abs() < 2.0, "{was} to {now}");
    }
}

#[test]
fn captions_tab_cancel_ends_a_read() {
    let mut h = open(vm(CueList::Reading));
    h.get_by_label(labels::CANCEL).click();
    h.run();
    assert_eq!(h.state().actions, [Action::CancelCues]);
}

/// Height of the playhead line: the short line in the text colour over the track.
fn playhead_y(h: &Harness<'_, Panel>) -> f32 {
    let (left, ink) = (list_rect(h).left(), theme::now().text);
    shapes(h)
        .into_iter()
        .find_map(|s| match s {
            egui::Shape::LineSegment { points, stroke }
                if stroke.color == ink && points[0].x > left && points[1].x < left + 100.0 =>
            {
                Some(points[0].y)
            }
            _ => None,
        })
        .expect("a playhead")
}

fn pointer(h: &mut Harness<'_, Panel>, pos: egui::Pos2, pressed: bool) {
    h.event(egui::Event::PointerMoved(pos));
    h.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    });
    h.step();
}

#[test]
fn captions_tab_rail_playhead_moves_down_between_cues() {
    let mut h = open(vm(ready(cues(3))));
    let mut last = f32::MIN;
    // In a cue, in the silence after it, at the next cue and past it.
    for position in [0.0, 0.7, 1.7, 2.0, 2.9] {
        at(&mut h, position);
        let y = playhead_y(&h);
        assert!(y > last, "{position} s at {y}, before {last}");
        last = y;
    }
    at(&mut h, 2.0);
    let cue = painted(&h, "cue 1").unwrap();
    assert!((playhead_y(&h) - cue.center().y).abs() < 4.0);
}

#[test]
fn captions_tab_rail_press_seeks_and_drag_scrubs() {
    let mut h = open(vm(ready(cues(3))));
    let x = list_rect(&h).left() + 10.0;
    let first = painted(&h, "cue 0").unwrap().center().y;
    let second = painted(&h, "cue 1").unwrap().center().y;
    pointer(&mut h, egui::pos2(x, second), true);
    let [Action::SeekTo(t)] = h.state().actions[..] else {
        panic!("{:?}", h.state().actions);
    };
    assert!((t - 2.0).abs() < 0.2, "{t}");
    // Half a row up is half way between the two cue times.
    h.event(egui::Event::PointerMoved(egui::pos2(
        x,
        (first + second) / 2.0,
    )));
    h.step();
    let Some(&Action::Scrub(t)) = h.state().actions.last() else {
        panic!("{:?}", h.state().actions);
    };
    assert!((t - 1.0).abs() < 0.2, "{t}");
    pointer(&mut h, egui::pos2(x, (first + second) / 2.0), false);
    assert_eq!(h.state().actions.last(), Some(&Action::SeekTo(t)));
}

#[test]
fn captions_tab_hover_gives_the_first_and_last_timecode() {
    let mut list = cues(3);
    list[1].start = 2.0;
    list[1].end = 3.5;
    let mut h = open(vm(ready(list)));
    let over = painted(&h, "cue 1").unwrap().center();
    h.hover_at(over);
    h.run_steps(30);
    let t = &h.state().vm.transport;
    // 25 fps: on screen from frame 50 up to, not on, the frame at 3.5 s.
    for (word, frame) in [(labels::FRAME_FROM, 50), (labels::FRAME_TO, 87)] {
        let time = frame_timecode_at(t, f64::from(frame) / 25.0);
        let want = format!("{word} {time}");
        let shown = texts(&h);
        assert!(shown.iter().any(|x| x.contains(&want)), "{want}: {shown:?}");
    }
}

/// The player lands on a frame start. A rail press must ask for one, or the list waits for a time
/// that never comes.
#[test]
fn captions_tab_rail_press_holds_only_until_the_player_arrives() {
    let mut h = open(vm(ready(cues(100))));
    let x = list_rect(&h).left() + 10.0;
    let y = painted(&h, "cue 1").unwrap().center().y + 3.0;
    pointer(&mut h, egui::pos2(x, y), true);
    pointer(&mut h, egui::pos2(x, y), false);
    let Some(&Action::SeekTo(t)) = h.state().actions.last() else {
        panic!("{:?}", h.state().actions);
    };
    assert!(
        (t * 25.0 - (t * 25.0).round()).abs() < 1e-6,
        "not a frame start: {t}"
    );
    at(&mut h, t);
    at(&mut h, 60.0);
    steady(&h, 30);
}

#[test]
fn captions_tab_minute_mark_scrolls_up_and_parks() {
    let mut h = open(vm(ready(cues(100))));
    let tops = |h: &Harness<'_, Panel>, text: &str| -> Vec<f32> {
        let top = list_rect(h).top();
        text_rects(h)
            .into_iter()
            .filter(|(t, _)| t == text)
            .map(|(_, r)| r.top() - top)
            .collect()
    };
    let parked = tops(&h, "01:00:00:00")[0];
    // Cue 30 starts the second minute. Its mark comes up from below and stops at the same place.
    let mut last = f32::MAX;
    for _ in 0..300 {
        wheel(&mut h, -8.0);
        let Some(&y) = tops(&h, "01:01:00:00").first() else {
            continue;
        };
        assert!(y <= last + 0.5, "moved down: {y} after {last}");
        assert!(y >= parked - 0.5, "went past the top: {y}");
        last = y;
        if y - parked < 0.5 {
            break;
        }
    }
    assert!((last - parked).abs() < 0.5, "{last} against {parked}");
    wheel(&mut h, -40.0);
    assert!((tops(&h, "01:01:00:00")[0] - parked).abs() < 0.5);
}

#[test]
fn captions_tab_row_times_sit_under_the_same_digits_of_the_mark() {
    let h = open(vm(ready(cues(3))));
    let mark = painted(&h, "01:00:00:00").unwrap();
    let time = painted(&h, "02:00").unwrap();
    assert!(
        (time.right() - mark.right()).abs() < 1.0,
        "{time:?} {mark:?}"
    );
}

#[test]
fn captions_tab_slides_with_a_timeline_scrub() {
    let mut h = open(vm(ready(cues(100))));
    at(&mut h, 60.0);
    let mut last = f32::MAX;
    for step in 1..=6 {
        let to = 60.0 + f64::from(step) * 0.3;
        h.state_mut().view.scrub = Some(Scrub {
            last: to,
            moved: true,
        });
        // The player lags and jumps; the list goes by the scrub.
        h.state_mut().vm.transport.position = if step % 2 == 0 { 40.0 } else { 80.0 };
        h.run_steps(8);
        let y = depth(&h, 31);
        assert!(y < last, "step {step}: {y} after {last}");
        last = y;
    }
}

#[test]
fn captions_tab_rail_press_holds_while_the_player_is_slow() {
    let mut h = open(vm(ready(cues(100))));
    let x = list_rect(&h).left() + 10.0;
    let y = painted(&h, "cue 5").unwrap().center().y + 3.0;
    pointer(&mut h, egui::pos2(x, y), true);
    pointer(&mut h, egui::pos2(x, y), false);
    // Past the time the timeline holds a seek, and short of the time the list does.
    h.run_steps(7);
    let held = depth(&h, 5);
    assert!(held < y - list_rect(&h).top() - 20.0, "{held}");
}

#[test]
fn cue_lists_never_share_an_id() {
    let mut ids = std::collections::HashSet::new();
    for _ in 0..200 {
        assert!(ids.insert(Cues::new(cues(300)).id()), "an old id came back");
    }
}

#[test]
fn captions_tab_rail_press_in_a_last_cue_with_no_end_stays_in_the_row() {
    // The reader gives this end to a last cue whose packet has no duration.
    let mut list = cues(3);
    list[2].end = f64::INFINITY;
    let mut vm = vm(ready(list));
    vm.transport.duration = 100.0;
    let mut h = open(vm);
    let row = painted(&h, "cue 2").expect("not in view");
    let track = egui::pos2(list_rect(&h).left() + 40.0, row.center().y);
    pointer(&mut h, track, true);
    let Some(Action::SeekTo(to)) = h.state().actions.last().cloned() else {
        panic!("no seek: {:?}", h.state().actions);
    };
    // The press is in the middle of a one-line row that starts at 4 s, in a file of 100 s.
    assert!((4.0..=6.0).contains(&to), "the press goes to {to} s");
}
