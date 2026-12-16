use anyplay_app::measure::{LoudnessJob, Tools};
use anyplay_app::release::{destroy_on_release_thread, run};
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session};
use anyplay_jobs::CancelToken;
use anyplay_meters::scan::{ScanError, ScanOutcome};
use anyplay_probe::{MediaInfo, PacketScan, ProbeError};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

type Log = Arc<Mutex<Vec<&'static str>>>;

struct Fake(Log);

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
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        self.0.lock().unwrap().push("player released");
        None
    }
}

#[test]
fn release_order() {
    // The steps of SPEC 10.2: children, then the player (stop, render context, core), then the
    // results.
    let log: Log = Arc::default();
    let (a, b) = (log.clone(), log.clone());
    let player = Some(Box::new(Fake(log.clone())) as Box<dyn Player>);
    run(
        move || a.lock().unwrap().push("children killed"),
        player,
        move || b.lock().unwrap().push("results dropped"),
    );
    assert_eq!(
        *log.lock().unwrap(),
        ["children killed", "player released", "results dropped"]
    );
    // No player: the other steps still run, in order.
    log.lock().unwrap().clear();
    let (a, b) = (log.clone(), log.clone());
    assert!(
        run(
            move || a.lock().unwrap().push("c"),
            None,
            move || b.lock().unwrap().push("r")
        )
        .is_none()
    );
    assert_eq!(*log.lock().unwrap(), ["c", "r"]);
}

#[test]
fn render_context_is_freed_before_the_core() {
    let log: Log = Arc::default();
    let (tx, rx) = mpsc::channel();
    let l = log.clone();
    let h = destroy_on_release_thread(Some(rx), Duration::from_secs(5), move || {
        l.lock().unwrap().push("core destroyed")
    })
    .unwrap();
    // The GL thread has not answered: the core stays.
    std::thread::sleep(Duration::from_millis(150));
    assert!(
        log.lock().unwrap().is_empty(),
        "the core went before the render context"
    );
    log.lock().unwrap().push("render context freed");
    tx.send(()).unwrap();
    h.join().unwrap();
    assert_eq!(
        *log.lock().unwrap(),
        ["render context freed", "core destroyed"]
    );
}

#[test]
fn a_silent_gl_thread_delays_the_core_only_so_long() {
    let log: Log = Arc::default();
    let (_tx, rx) = mpsc::channel::<()>();
    let l = log.clone();
    let t0 = Instant::now();
    let h = destroy_on_release_thread(Some(rx), Duration::from_millis(100), move || {
        l.lock().unwrap().push("core destroyed")
    })
    .unwrap();
    h.join().unwrap();
    assert!(t0.elapsed() >= Duration::from_millis(100));
    assert!(t0.elapsed() < Duration::from_secs(3));
    assert_eq!(*log.lock().unwrap(), ["core destroyed"]);

    // A sender that is gone (the surface was dropped) is an answer: no wait.
    let (tx, rx) = mpsc::channel::<()>();
    drop(tx);
    let t0 = Instant::now();
    let h = destroy_on_release_thread(Some(rx), Duration::from_secs(5), || {}).unwrap();
    h.join().unwrap();
    assert!(t0.elapsed() < Duration::from_secs(2));
    // No render context at all (headless): destroy at once.
    destroy_on_release_thread(None, Duration::from_secs(5), || {})
        .unwrap()
        .join()
        .unwrap();
}

/// A probe that runs until it is cancelled, and says when its "child" is gone.
struct Hang(Log);

impl Tools for Hang {
    fn header(&self, _: &Path, cancel: &CancelToken) -> Result<MediaInfo, ProbeError> {
        while !cancel.is_cancelled() {
            std::thread::sleep(Duration::from_millis(2));
        }
        self.0.lock().unwrap().push("children gone");
        Err(ProbeError::Cancelled)
    }
    fn packets(
        &self,
        _: &Path,
        _: Option<f64>,
        _: Option<(f64, f64)>,
        _: &CancelToken,
        _: &mut dyn FnMut(u8),
    ) -> Result<PacketScan, ProbeError> {
        Err(ProbeError::Cancelled)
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

fn file(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("anyplay-release-{}-{name}", std::process::id()));
    std::fs::write(&p, b"x").unwrap();
    p
}

#[test]
fn session_close_runs_the_steps_in_order() {
    let log: Log = Arc::default();
    let l = log.clone();
    let mut s = Session::with_tools(
        Box::new(move || Ok(Box::new(Fake(l.clone())) as Box<dyn Player>)),
        Arc::new(Hang(log.clone())),
        None,
    );
    let f = file("order.bin");
    s.open(&f);
    assert!(s.player_ref().is_some());
    s.close();
    // The probe child is gone before the player is released.
    assert_eq!(*log.lock().unwrap(), ["children gone", "player released"]);
    assert!(s.player_ref().is_none());
    assert!(s.media().is_none());

    // Open over an open file is the same steps, once for the first file.
    log.lock().unwrap().clear();
    s.open(&f);
    s.open(&f);
    assert_eq!(
        *log.lock().unwrap(),
        ["children gone", "player released"],
        "the second open released the first"
    );
    s.close();
    assert_eq!(log.lock().unwrap().len(), 4);
    let _ = std::fs::remove_file(f);
}
