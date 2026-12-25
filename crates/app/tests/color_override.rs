//! The color tag conflict and the overrides at the session level, with a fake player and tools.
//! The picture and the scopes are in `color_picture.rs`.

use anyplay_app::measure::{LoudnessJob, Tools};
use anyplay_app::session::{FileView, PictureInfo, Player, PlayerEvent, Session};
use anyplay_jobs::CancelToken;
use anyplay_meters::scan::{ScanError, ScanOutcome};
use anyplay_player::video_info::{Decoder, VideoReport};
use anyplay_probe::{
    ColorField, ColorOverrides, ColorTags, MediaInfo, PacketScan, PlayerColor, ProbeError,
    TagSources, parse_ffprobe,
};
use anyplay_ui::labels;
use anyplay_ui::model::{ColorTag, FactId, FactValue, FaultKind, Field};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

struct Fake {
    container: &'static str,
    transfer: &'static str,
    header_fails: bool,
    sources: Result<Option<TagSources>, ProbeError>,
    tag_reads: AtomicUsize,
}

fn none() -> ProbeError {
    ProbeError::ToolNotFound { tried: Vec::new() }
}

impl Tools for Fake {
    fn header(&self, _: &Path, _: &CancelToken) -> Result<MediaInfo, ProbeError> {
        if self.header_fails {
            return Err(none());
        }
        Ok(parse_ffprobe(&format!(
            r#"{{"streams":[{{"index":0,"codec_type":"video","codec_name":"h264","width":1920,
            "height":1080,"pix_fmt":"yuv420p","color_range":"tv","color_space":"bt2020nc",
            "color_transfer":"{}","color_primaries":"bt2020"}}],
            "format":{{"format_name":"{}","duration":"10.0"}}}}"#,
            self.transfer, self.container
        ))
        .unwrap())
    }
    fn tag_sources(&self, _: &Path, _: &CancelToken) -> Result<Option<TagSources>, ProbeError> {
        self.tag_reads.fetch_add(1, Ordering::SeqCst);
        self.sources.clone()
    }
    fn packets(
        &self,
        _: &Path,
        _: Option<f64>,
        _: Option<(f64, f64)>,
        _: &CancelToken,
        _: &mut dyn FnMut(u8),
    ) -> Result<PacketScan, ProbeError> {
        Err(none())
    }
    fn loudness(
        &self,
        _: &LoudnessJob,
        _: &CancelToken,
        _: &mut dyn FnMut(f32),
    ) -> Result<ScanOutcome, ScanError> {
        Err(ScanError::Failed { last_error: None })
    }
}

type Sent = Rc<RefCell<Vec<ColorOverrides>>>;

struct FakePlayer {
    events: Vec<PlayerEvent>,
    sent: Sent,
}

impl Player for FakePlayer {
    fn load(&mut self, _: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut self.events)
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    /// What the bitstream says: SDR BT.709.
    fn video_report(&mut self) -> Option<VideoReport> {
        Some(VideoReport {
            color: PlayerColor {
                primaries: Some("bt.709".into()),
                transfer: Some("bt.1886".into()),
                matrix: Some("bt.709".into()),
                range: Some("limited".into()),
            },
            mastering_display: None,
            content_light_level: None,
            tone_mapped: false,
            decoder: Decoder {
                name: "h264".into(),
                hardware: false,
            },
            pixel_format: Some("yuv420p".into()),
            width: 1920,
            height: 1080,
        })
    }
    fn set_color(&mut self, o: &ColorOverrides) {
        self.sent.borrow_mut().push(*o);
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
}

fn tags(primaries: &str, transfer: &str, matrix: &str) -> ColorTags {
    ColorTags {
        primaries: Some(primaries.into()),
        transfer: Some(transfer.into()),
        matrix: Some(matrix.into()),
        range: Some("tv".into()),
    }
}

fn disagreeing() -> TagSources {
    TagSources {
        codec: Some("h264".into()),
        container: tags("bt2020", "smpte2084", "bt2020nc"),
        bitstream: tags("bt709", "bt709", "bt709"),
    }
}

fn fake(sources: Result<Option<TagSources>, ProbeError>) -> Fake {
    Fake {
        container: "mov,mp4,m4a,3gp,3g2,mj2",
        transfer: "bt709",
        header_fails: false,
        sources,
        tag_reads: AtomicUsize::new(0),
    }
}

fn file(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("anyplay-color-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, b"not a real clip").unwrap();
    path
}

fn session(tools: Fake) -> (Session, Arc<Fake>, Sent) {
    let (tools, sent) = (Arc::new(tools), Sent::default());
    let log = sent.clone();
    let make = Box::new(move || {
        Ok(Box::new(FakePlayer {
            events: vec![PlayerEvent::FirstFrame],
            sent: log.clone(),
        }) as Box<dyn Player>)
    });
    (Session::with_tools(make, tools.clone(), None), tools, sent)
}

/// Polls until `done`, or for `limit` when it never is.
fn poll(s: &mut Session, limit: Duration, done: impl Fn(&FileView) -> bool) -> FileView {
    let end = Instant::now() + limit;
    loop {
        s.poll();
        let v = s.file_view();
        if done(&v) || Instant::now() > end {
            return v;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

const LONG: Duration = Duration::from_secs(5);
const SHORT: Duration = Duration::from_millis(150);

fn has(v: &FileView, kind: FaultKind) -> bool {
    v.faults.iter().any(|f| f.kind == kind)
}

fn cell_tags(v: &FileView) -> Vec<String> {
    let cell = v.fact_strip.cell(FactId::Color);
    cell.tags.iter().map(|t| t.text.clone()).collect()
}

fn cell_text(v: &FileView) -> String {
    match v.fact_strip.cell(FactId::Color).value.clone() {
        FactValue::Text(t) => t,
        other => format!("{other:?}"),
    }
}

fn tag(v: &FileView, tag: ColorTag) -> &anyplay_ui::model::ColorTagRow {
    v.tabs.color.tags.iter().find(|r| r.tag == tag).unwrap()
}

#[test]
fn a_tag_conflict_is_a_caution_with_both_values() {
    let (mut s, tools, _) = session(Fake {
        transfer: "smpte2084",
        ..fake(Ok(Some(disagreeing())))
    });
    s.open(&file("conflict.mp4"));
    let v = poll(&mut s, LONG, |v| has(v, FaultKind::ColorConflict));
    assert!(has(&v, FaultKind::ColorConflict), "{:?}", v.faults);
    assert_eq!(tools.tag_reads.load(Ordering::SeqCst), 1);
    assert_eq!(cell_tags(&v), [labels::CONFLICT]);
    // The strip has what the picture has, not the tag that lost.
    assert_eq!(cell_text(&v), "BT.709 LIMITED SDR");
    let matrix = tag(&v, ColorTag::Matrix);
    let both = Some(("BT.2020 NC".to_owned(), "BT.709".to_owned()));
    assert_eq!(matrix.conflict, both);
    assert_eq!(matrix.in_use.as_deref(), Some("BT.709"));
    assert_eq!(tag(&v, ColorTag::Range).conflict, None);
    // It belongs to this file.
    s.close();
    assert!(!has(&s.file_view(), FaultKind::ColorConflict));
}

#[test]
fn a_file_without_two_tag_places_starts_no_second_read() {
    let (mut s, tools, _) = session(Fake {
        container: "avi",
        ..fake(Ok(Some(disagreeing())))
    });
    s.open(&file("one-place.avi"));
    poll(&mut s, LONG, |v| !v.tabs.color.tags.is_empty());
    let v = poll(&mut s, SHORT, |_| false);
    assert_eq!(tools.tag_reads.load(Ordering::SeqCst), 0);
    assert!(!has(&v, FaultKind::ColorConflict));
}

#[test]
fn a_second_read_that_fails_gives_no_caution() {
    for sources in [Err(none()), Ok(None)] {
        let (mut s, tools, _) = session(fake(sources));
        s.open(&file("silent.mp4"));
        poll(&mut s, LONG, |_| {
            tools.tag_reads.load(Ordering::SeqCst) == 1
        });
        let v = poll(&mut s, SHORT, |_| false);
        assert!(v.faults.is_empty(), "{:?}", v.faults);
        assert!(cell_tags(&v).iter().all(|t| t != labels::CONFLICT));
    }
}

#[test]
fn an_override_shows_next_to_the_file_tag_and_one_press_sets_auto() {
    let (mut s, _, sent) = session(fake(Ok(None)));
    s.open(&file("override.mp4"));
    poll(&mut s, LONG, |v| !tag_rows_empty(v));
    s.override_color(ColorField::Matrix, Some("bt.601"));
    s.override_color(ColorField::Range, Some("full"));
    let v = s.file_view();
    assert!(has(&v, FaultKind::ColorOverride));
    assert_eq!(cell_tags(&v), [labels::OVERRIDE]);
    assert_eq!(cell_text(&v), "BT.709 FULL SDR");
    let matrix = tag(&v, ColorTag::Matrix);
    assert_eq!(matrix.file, Field::Header("BT.2020 NC".into()));
    assert_eq!(matrix.in_use.as_deref(), Some("BT.601"));
    assert_eq!(
        matrix.chosen.map(|n| matrix.choices[n].as_str()),
        Some("BT.601")
    );
    // The scopes and the view aids read the same two values.
    assert_eq!(s.signal(), (Some("bt.601"), Some("full")));
    let set = ColorOverrides {
        matrix: Some("bt.601"),
        range: Some("full"),
        ..Default::default()
    };
    assert_eq!(sent.borrow().last(), Some(&set));

    s.color_auto();
    assert_eq!(sent.borrow().last(), Some(&ColorOverrides::default()));
    let v = s.file_view();
    assert!(!has(&v, FaultKind::ColorOverride));
    assert!(!cell_tags(&v).contains(&labels::OVERRIDE.to_owned()));
    assert_eq!(s.signal(), (Some("bt.709"), Some("limited")));
}

fn tag_rows_empty(v: &FileView) -> bool {
    v.tabs.color.tags.is_empty()
}

#[test]
fn an_override_ends_with_the_file() {
    let (mut s, _, sent) = session(fake(Ok(None)));
    let set = |s: &mut Session| {
        s.open(&file("first.mp4"));
        poll(s, LONG, |v| !tag_rows_empty(v));
        s.override_color(ColorField::Transfer, Some("pq"));
        assert!(has(&s.file_view(), FaultKind::ColorOverride));
        sent.borrow_mut().clear();
    };
    set(&mut s);
    s.open(&file("second.mp4"));
    let v = poll(&mut s, LONG, |v| !tag_rows_empty(v));
    assert!(!has(&v, FaultKind::ColorOverride));
    assert_eq!(s.color_overrides(), Some(ColorOverrides::default()));
    // The next player hears of no override at all.
    assert!(sent.borrow().is_empty());
    set(&mut s);
    s.close();
    assert_eq!(s.color_overrides(), None);
    assert_eq!(s.signal(), (None, None));
}

#[test]
fn a_header_that_did_not_read_still_takes_an_override() {
    let (mut s, _, _) = session(Fake {
        header_fails: true,
        ..fake(Ok(None))
    });
    s.open(&file("no-header.mp4"));
    let v = poll(&mut s, LONG, |v| !tag_rows_empty(v));
    let matrix = tag(&v, ColorTag::Matrix);
    assert_eq!(matrix.file, Field::NotInHeader);
    assert!(!matrix.assumed && !matrix.choices.is_empty());
    assert_eq!(matrix.in_use.as_deref(), Some("BT.709"));
    s.override_color(ColorField::Primaries, Some("bt.2020"));
    let v = s.file_view();
    assert_eq!(cell_tags(&v), [labels::OVERRIDE]);
    assert_eq!(cell_text(&v), "BT.2020 LIMITED SDR");
}

/// The develop makes the color of a photo, not a tag, so there is nothing to put a value over.
#[test]
fn a_photo_takes_no_override() {
    let (s, _, sent) = session(fake(Ok(None)));
    let mut s = s.with_photo_reader(Arc::new(|_: &Path| {
        Err(std::io::Error::other("not read").into())
    }));
    let path = file("photo.heic");
    std::fs::write(&path, b"\0\0\0\x18ftypheic\0\0\0\0mif1heic").unwrap();
    s.open(&path);
    s.file_view();
    assert_eq!(s.color_overrides(), None);
    s.override_color(ColorField::Matrix, Some("bt.601"));
    assert!(sent.borrow().is_empty());
}
