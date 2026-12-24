//! A photo: its facts in the tabs and the strip, and the session that opens it as a still.

use anyplay_app::photo;
use anyplay_photo::{PhotoFacts, PhotoKind, PictureColor, RAW_FORMATS};
use anyplay_ui::labels;
use anyplay_ui::model::{FactId, FactTag, FactValue, Field};

fn cr2() -> PhotoFacts {
    PhotoFacts {
        kind: PhotoKind::Raw(*RAW_FORMATS.iter().find(|f| f.extension == "cr2").unwrap()),
        make: Some("Canon".into()),
        model: Some("Canon EOS R5".into()),
        lens: Some("RF50mm F1.2 L USM".into()),
        iso: Some(400),
        shutter_s: Some(1.0 / 250.0),
        aperture: Some(2.8),
        focal_mm: Some(50.0),
        capture_time: Some("2026-12-16 10:30:05".into()),
        raw_size: Some((8192, 5464)),
        bit_depth: Some(14),
        size: (8192, 5464),
        color: PictureColor::SRGB,
    }
}

fn value(rows: &[anyplay_ui::model::Row], name: &str) -> Field {
    rows.iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .value
        .clone()
}

#[test]
fn photo_rows_fill_the_file_tab_and_the_strip() {
    let f = cr2();
    let rows = photo::file_rows(&f);
    let names: Vec<_> = rows.iter().map(|r| r.name).collect();
    assert_eq!(
        names,
        [
            labels::MAKE,
            labels::MODEL,
            labels::LENS,
            labels::ISO,
            labels::SHUTTER,
            labels::APERTURE,
            labels::FOCAL_LENGTH,
            labels::CAPTURE_TIME,
            labels::RAW_SIZE,
            labels::BIT_DEPTH,
        ]
    );
    assert_eq!(
        value(&rows, labels::SHUTTER),
        Field::Header("1/250 s".into())
    );
    assert_eq!(
        value(&rows, labels::RAW_SIZE),
        Field::Header("8192\u{d7}5464".into())
    );
    let meta = photo::meta_group(&f);
    assert_eq!(meta.section, labels::PHOTO);
    assert!(
        meta.tags
            .contains(&(labels::APERTURE.into(), "f/2.8".into()))
    );

    let strip = photo::fact_strip(&f);
    let text = |id| match &strip.cell(id).value {
        FactValue::Text(t) => t.clone(),
        other => format!("{other:?}"),
    };
    assert_eq!(text(FactId::Codec), "CANON CR2");
    assert_eq!(text(FactId::FrameSize), "8192\u{d7}5464");
    assert_eq!(text(FactId::Color), "SRGB FULL SDR");
    assert_eq!(text(FactId::Duration), labels::STILL);
    assert_eq!(text(FactId::Audio), labels::NO_AUDIO);
    for id in [FactId::FrameRate, FactId::Scan, FactId::BitRate] {
        assert_eq!(strip.cell(id).value, FactValue::NoHeader, "{id:?}");
    }
}

#[test]
fn photo_with_an_assumed_color_shows_the_assumed_tag() {
    let mut f = cr2();
    assert!(photo::fact_strip(&f).cell(FactId::Color).tags.is_empty());
    f.color.assumed = true;
    let cell = photo::fact_strip(&f).cell(FactId::Color);
    assert_eq!(cell.value, FactValue::Text("SRGB FULL SDR".into()));
    assert_eq!(cell.tags, [FactTag::new(labels::ASSUMED)]);
}

#[test]
fn missing_photo_fact_shows_not_in_header() {
    let f = PhotoFacts {
        lens: None,
        iso: None,
        shutter_s: None,
        capture_time: None,
        ..cr2()
    };
    let rows = photo::file_rows(&f);
    for name in [
        labels::LENS,
        labels::ISO,
        labels::SHUTTER,
        labels::CAPTURE_TIME,
    ] {
        assert_eq!(value(&rows, name), Field::NotInHeader, "{name}");
    }
    assert_eq!(value(&rows, labels::MAKE), Field::Header("Canon".into()));
    // The METADATA tree leaves a missing value out.
    let meta = photo::meta_group(&f);
    assert!(!meta.tags.iter().any(|(k, _)| k == labels::LENS));
}

mod session {
    use super::cr2;
    use anyplay_app::session::{FailKind, PictureInfo, Player, PlayerEvent, Session, State};
    use anyplay_photo::PhotoError;
    use anyplay_ui::labels;
    use anyplay_ui::model::FactId;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    struct Fake;

    impl Player for Fake {
        fn load(&mut self, _: &Path) -> Result<(), String> {
            Ok(())
        }
        fn poll(&mut self) -> Vec<PlayerEvent> {
            vec![PlayerEvent::FirstFrame]
        }
        fn picture(&self) -> Option<PictureInfo> {
            None
        }
        fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
            None
        }
    }

    fn file(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("anyplay-photo-{}-{name}", std::process::id()));
        std::fs::write(&p, b"II*\0\x08\0\0\0\0\0\0\0").unwrap();
        p
    }

    fn poll_until(s: &mut Session, done: impl Fn(&mut Session) -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !done(s) {
            s.poll();
            assert!(Instant::now() < end, "timed out: {:?}", s.state());
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn photo_opens_as_a_still_with_its_facts() {
        let path = file("a.cr2");
        let mut s = Session::new(Box::new(|| Ok(Box::new(Fake) as Box<dyn Player>)))
            .with_photo_reader(Arc::new(|_| Ok(cr2())));
        s.open(&path);
        // A still from the start: the transport takes no command before the facts arrive.
        assert!(s.is_still());
        poll_until(&mut s, |s| {
            s.photo().is_some() && matches!(s.state(), State::Ready { .. })
        });
        let v = s.file_view(false);
        assert_eq!(v.tabs.file.photo.len(), 10);
        assert!(
            v.tabs
                .metadata
                .groups
                .iter()
                .any(|g| g.section == labels::PHOTO)
        );
        assert_eq!(
            v.fact_strip.cell(FactId::Duration).value,
            anyplay_ui::model::FactValue::Text(labels::STILL.into())
        );
        // No ffprobe ran: a photo has no probe failure.
        assert!(v.faults.is_empty(), "{:?}", v.faults);
        s.close();
        assert!(s.photo().is_none());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn photo_that_cannot_be_read_fails_with_the_format() {
        let path = file("b.dng");
        let mut s = Session::new(Box::new(|| Ok(Box::new(Fake) as Box<dyn Player>)))
            .with_photo_reader(Arc::new(|p| {
                anyplay_photo::header_with(anyplay_photo::Backends::NONE, p)
                    .and(Err(PhotoError::NotAPhoto))
            }));
        s.open(&path);
        poll_until(&mut s, |s| matches!(s.state(), State::Failed { .. }));
        match s.state() {
            State::Failed { failure, .. } => {
                assert_eq!(failure.kind, FailKind::CannotPlay);
                assert!(
                    failure.reason.contains("DNG is not available"),
                    "{}",
                    failure.reason
                );
            }
            other => panic!("{other:?}"),
        }
        std::fs::remove_file(path).unwrap();
    }

    /// SPEC 10.2: a header read on a share that does not answer cannot hold the window.
    #[test]
    fn close_does_not_wait_for_a_photo_header() {
        let path = file("slow.cr2");
        let (answer, share) = std::sync::mpsc::channel::<()>();
        let share = std::sync::Mutex::new(share);
        let mut s = Session::new(Box::new(|| Ok(Box::new(Fake) as Box<dyn Player>)))
            .with_photo_reader(Arc::new(move |_| {
                let _ = share.lock().unwrap().recv_timeout(Duration::from_secs(3));
                Ok(cr2())
            }));
        s.open(&path);
        let t = Instant::now();
        s.close();
        let took = t.elapsed();
        assert!(took < Duration::from_secs(1), "close took {took:?}");
        // The thread still counts as a part of the release until its read ends.
        assert!(s.release_pending());
        answer.send(()).unwrap();
        s.wait_released(Duration::from_secs(2));
        assert!(!s.release_pending());
        assert!(s.photo().is_none());
        std::fs::remove_file(path).unwrap();
    }
}
