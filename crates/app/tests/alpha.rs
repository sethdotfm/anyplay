//! A track with alpha: the header probe finds it, the picture gets the ALPHA badge and the
//! ALPHA VIEW control, and the player is told to keep the alpha plane (SPEC 7.15).

use anyplay_app::app::view_model_for;
use anyplay_app::measure::{LoudnessJob, NoTools, Tools, Wake};
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session};
use anyplay_app::settings::Settings;
use anyplay_jobs::CancelToken;
use anyplay_meters::scan::{ScanError, ScanOutcome};
use anyplay_probe::{MediaInfo, PacketScan, ProbeError, parse_ffprobe};
use anyplay_ui::labels;
use anyplay_ui::model::FactId;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread::JoinHandle;

/// The ProRes fixture with its pixel format replaced.
struct Probe(&'static str);

impl Tools for Probe {
    fn header(&self, _: &Path, _: &CancelToken) -> Result<MediaInfo, ProbeError> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../probe/tests/fixtures/mov_prores_16ch.json");
        let json = std::fs::read_to_string(path).unwrap();
        let json = json.replacen("\"yuv422p10le\"", &format!("\"{}\"", self.0), 1);
        Ok(parse_ffprobe(&json).unwrap())
    }
    fn packets(
        &self,
        f: &Path,
        d: Option<f64>,
        r: Option<(f64, f64)>,
        c: &CancelToken,
        p: &mut dyn FnMut(u8),
    ) -> Result<PacketScan, ProbeError> {
        NoTools.packets(f, d, r, c, p)
    }
    fn loudness(
        &self,
        j: &LoudnessJob,
        c: &CancelToken,
        p: &mut dyn FnMut(f32),
    ) -> Result<ScanOutcome, ScanError> {
        NoTools.loudness(j, c, p)
    }
}

struct Fake(Rc<RefCell<u32>>);

impl Player for Fake {
    fn load(&mut self, _: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        Vec::new()
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn keep_alpha(&mut self) {
        *self.0.borrow_mut() += 1;
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
}

fn temp_file(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("anyplay-alpha-{}-{name}", std::process::id()));
    std::fs::write(&p, b"x").unwrap();
    p
}

/// Opens a file whose header has `pix_fmt` and returns the session after the probe's answer.
fn opened(pix_fmt: &'static str) -> (Session, Rc<RefCell<u32>>) {
    let calls: Rc<RefCell<u32>> = Rc::default();
    let c = calls.clone();
    let (tx, rx) = channel();
    let tx = std::sync::Mutex::new(tx);
    let wake: Wake = Arc::new(move || {
        let _ = tx.lock().unwrap().send(());
    });
    let mut session = Session::with_tools(
        Box::new(move || Ok(Box::new(Fake(c.clone())) as Box<dyn Player>)),
        Arc::new(Probe(pix_fmt)),
        Some(wake),
    );
    session.open(&temp_file(pix_fmt));
    assert!(
        !session.has_alpha(),
        "nothing is known before the probe answers"
    );
    rx.recv().unwrap();
    session.poll();
    (session, calls)
}

#[test]
fn alpha_track_shows_tag_and_decodes_in_software() {
    let (mut session, calls) = opened("yuva444p12le");
    assert!(session.has_alpha());
    assert_eq!(*calls.borrow(), 1, "the player is told once");
    let vm = view_model_for(&mut session, false, &Settings::default(), &[]);
    assert!(vm.picture.alpha);
    let codec = vm.fact_strip.cell(FactId::Codec);
    assert!(
        codec
            .tags
            .iter()
            .any(|t| t.text == labels::ALPHA && !t.caution),
        "{:?}",
        codec.tags
    );
    session.poll();
    assert_eq!(*calls.borrow(), 1, "a later poll does not tell it again");

    let (mut session, calls) = opened("yuv422p10le");
    assert!(!session.has_alpha());
    assert_eq!(*calls.borrow(), 0);
    let vm = view_model_for(&mut session, false, &Settings::default(), &[]);
    assert!(!vm.picture.alpha);
    let codec = vm.fact_strip.cell(FactId::Codec);
    assert!(!codec.tags.iter().any(|t| t.text == labels::ALPHA));
}
