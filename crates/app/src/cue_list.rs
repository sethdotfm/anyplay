//! The cues of the CAPTIONS tab (SPEC 7.19). Reading them demuxes the whole file, so it is a job:
//! one at a time, started for the track the tab shows, and dropped with the file. What it read is
//! kept until the file closes.

use crate::measure::{Tools, Wake};
use anyplay_jobs::CancelToken;
use anyplay_probe::{CaptionFormat, ProbeError};
use anyplay_ui::model::{Cue, CueList, Cues};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread::JoinHandle;

/// One track of one file on disk. Not the `sid`, which the header's list and mpv's list can give
/// differently.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CueSource {
    pub file: PathBuf,
    /// The stream index in the file. `None` reads the first subtitle stream of a sidecar.
    pub stream: Option<u32>,
}

struct Load {
    source: CueSource,
    cancel: CancelToken,
    rx: Receiver<Result<CueList, ProbeError>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Load {
    fn drop(&mut self) {
        // The child dies on cancel, so the join is short.
        self.cancel.cancel();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[derive(Default)]
pub struct CueCache {
    load: Option<Load>,
    done: HashMap<CueSource, CueList>,
}

impl CueCache {
    /// What was read for `source`, or `Reading` while its job runs.
    pub fn get(&self, source: &CueSource) -> Option<CueList> {
        if self.load.as_ref().is_some_and(|l| l.source == *source) {
            return Some(CueList::Reading);
        }
        self.done.get(source).cloned()
    }

    /// Starts the job for `source`, and ends the one for another track. `base` is the file time
    /// at the start of playback, which the cue times come to count from.
    pub fn start(
        &mut self,
        tools: Arc<dyn Tools>,
        source: CueSource,
        format: CaptionFormat,
        base: f64,
        wake: Option<Wake>,
    ) {
        self.load = None;
        let cancel = CancelToken::new();
        let (tx, rx) = mpsc::channel();
        let (token, job) = (cancel.clone(), source.clone());
        let thread = std::thread::Builder::new()
            .name("anyplay-cues".into())
            .spawn(move || {
                let r = tools
                    .cues(&job.file, job.stream, format, &token)
                    .map(|cues| list(cues, base));
                let _ = tx.send(r);
                if let Some(w) = wake {
                    w();
                }
            })
            .ok();
        self.load = Some(Load {
            source,
            cancel,
            rx,
            thread,
        });
    }

    /// Takes the answer of a job that ended. True when something changed.
    pub fn poll(&mut self) -> bool {
        let Some(load) = &self.load else {
            return false;
        };
        let answer = match load.rx.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Ok(Ok(list)) => list,
            Ok(Err(e)) => CueList::Failed(reason(&e)),
            // The thread did not start, or it ended with no answer.
            Err(TryRecvError::Disconnected) => CueList::Failed(String::new()),
        };
        let source = load.source.clone();
        self.load = None;
        self.done.insert(source, answer);
        true
    }

    /// Ends the job. What was read before stays.
    pub fn cancel(&mut self) {
        self.load = None;
    }

    /// Forgets the failures, so a new press reads again.
    pub fn retry(&mut self) {
        self.done.retain(|_, l| !matches!(l, CueList::Failed(_)));
    }
}

fn list(cues: Vec<anyplay_probe::Cue>, base: f64) -> CueList {
    if cues.is_empty() {
        return CueList::Empty;
    }
    CueList::Ready(Cues::new(
        cues.into_iter()
            .map(|c| Cue {
                start: (c.start - base).max(0.0),
                end: (c.end - base).max(0.0),
                text: c.text,
            })
            .collect(),
    ))
}

fn reason(e: &ProbeError) -> String {
    match e {
        ProbeError::Failed {
            stderr: Some(s), ..
        } => s.clone(),
        other => other.to_string(),
    }
}
