//! What the operator set on the monitor side stays true when a stream connects again.

use anyplay_app::audio::{AudioCmd, AudioSnapshot, TrackInfo};
use anyplay_app::session::{PictureInfo, Player, PlayerEvent, Session};
use anyplay_meters::model::ChannelMeter;
use anyplay_meters::parse::LoudnessSource;
use anyplay_player::live::LiveError;
use anyplay_stream::StreamSpec;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

type Sent = Rc<RefCell<Vec<(usize, AudioCmd)>>>;
type Events = Rc<RefCell<Vec<PlayerEvent>>>;

struct Fake {
    id: usize,
    sent: Sent,
    events: Events,
}

impl Player for Fake {
    fn load(&mut self, _: &Path) -> Result<(), String> {
        Ok(())
    }
    fn poll(&mut self) -> Vec<PlayerEvent> {
        std::mem::take(&mut *self.events.borrow_mut())
    }
    fn picture(&self) -> Option<PictureInfo> {
        None
    }
    fn audio(&self) -> Option<AudioSnapshot> {
        let quiet = ChannelMeter {
            bar_db: -20.0,
            rms_db: -23.0,
            hold_db: -18.0,
            highest_db: -18.0,
            no_signal: false,
            clip_pts: None,
            no_signal_pts: None,
        };
        Some(AudioSnapshot {
            tracks: vec![TrackInfo {
                channels: 2,
                layout: "stereo".into(),
            }],
            channels: vec![quiet; 2],
            channels_not_shown: 0,
            events: Vec::new(),
            uncounted_events: Vec::new(),
            loudness: None,
            source: LoudnessSource::Track(0),
        })
    }
    fn audio_command(&mut self, cmd: AudioCmd) {
        self.sent.borrow_mut().push((self.id, cmd));
    }
    fn release(self: Box<Self>) -> Option<JoinHandle<()>> {
        None
    }
}

/// A stream that plays on player 1, then `set`, a dropout, and the reconnect on player 2.
/// Returns the session and what player 2 was told.
fn reconnect(set: impl FnOnce(&mut Session)) -> (Session, Vec<AudioCmd>) {
    let (sent, events) = (Sent::default(), Events::default());
    let (s, e) = (sent.clone(), events.clone());
    let mut id = 0;
    let mut session =
        Session::new(Box::new(|| Err("no file player".into()))).with_streams(Box::new(move |_| {
            id += 1;
            Ok(Box::new(Fake {
                id,
                sent: s.clone(),
                events: e.clone(),
            }) as Box<dyn Player>)
        }));
    session.open_stream(StreamSpec::parse("rtsp://192.0.2.3/live").unwrap());
    events.borrow_mut().push(PlayerEvent::FirstFrame);
    session.poll();
    let _ = session.audio_view(-1.0);
    set(&mut session);
    events
        .borrow_mut()
        .push(PlayerEvent::LiveFailed(LiveError::CameraDisconnected));
    session.poll();
    session.poll_stream(Instant::now() + Duration::from_secs(2));
    events.borrow_mut().push(PlayerEvent::FirstFrame);
    session.poll();
    let _ = session.audio_view(-1.0);
    let all = sent.borrow().clone();
    let second = all.into_iter().filter(|(id, _)| *id == 2);
    (session, second.map(|(_, c)| c).collect())
}

#[test]
fn a_reconnected_stream_plays_the_mute_that_the_strip_shows() {
    let (mut session, sent) = reconnect(|s| s.toggle_mute(1));
    let shown = session.audio_view(-1.0).audio.channels[0].muted;
    let played = sent
        .iter()
        .any(|c| matches!(c, AudioCmd::SetMonitor(m) if m.mute.contains(&1)));
    assert_eq!(
        shown, played,
        "strip shows muted={shown}, player got {sent:?}"
    );
}
