//! The request for camera and microphone access. It is the one call that can show the system
//! prompt, so only `SystemRequester::request` makes it, and listing never reaches it (ADR 0011).

use crate::Permission;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    Camera,
    Microphone,
}

/// The answer to one request, which may come minutes later: the operator reads the prompt first.
/// Dropping it cancels interest in the answer. The prompt itself stays up until the operator
/// answers it, and the system keeps that answer for the next open.
#[derive(Debug)]
pub struct Pending {
    answer: Receiver<Permission>,
    done: Option<Permission>,
}

impl Pending {
    /// An open channel. The sender answers; fakes in tests answer late, or never, through it.
    pub fn channel() -> (Sender<Permission>, Pending) {
        let (tx, rx) = channel();
        (
            tx,
            Pending {
                answer: rx,
                done: None,
            },
        )
    }

    /// A request that the system settles without asking.
    pub fn ready(permission: Permission) -> Pending {
        let (tx, pending) = Pending::channel();
        let _ = tx.send(permission);
        pending
    }

    /// `None` while the operator has not answered. Never blocks. An answer that cannot arrive
    /// any more (the callback was dropped) reads as `Denied`, so a failure never opens a device.
    pub fn poll(&mut self) -> Option<Permission> {
        if self.done.is_none() {
            self.done = match self.answer.try_recv() {
                Ok(p) => Some(p),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Permission::Denied),
            };
        }
        self.done
    }

    /// Waits for the answer. For tests and tools, never for the window thread.
    pub fn wait(&mut self, timeout: Duration) -> Option<Permission> {
        if self.done.is_none() {
            self.done = match self.answer.recv_timeout(timeout) {
                Ok(p) => Some(p),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Some(Permission::Denied),
            };
        }
        self.done
    }
}

/// A seam so that nothing but the real window ever shows a system prompt.
pub trait Requester: Send + Sync {
    /// Starts the request and returns at once.
    fn request(&self, media: Media) -> Pending;
}

pub struct SystemRequester;

impl Requester for SystemRequester {
    fn request(&self, media: Media) -> Pending {
        #[cfg(test)]
        REAL_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        system_request(media)
    }
}

/// Counts entries to the real path, so a test can prove that listing never gets there.
#[cfg(test)]
pub(crate) static REAL_CALLS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

#[cfg(target_os = "macos")]
fn system_request(media: Media) -> Pending {
    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_av_foundation::{AVCaptureDevice, AVMediaTypeAudio, AVMediaTypeVideo};

    let kind = match media {
        Media::Camera => unsafe { AVMediaTypeVideo },
        Media::Microphone => unsafe { AVMediaTypeAudio },
    };
    let Some(kind) = kind else {
        return Pending::ready(Permission::Denied);
    };
    let (tx, pending) = Pending::channel();
    // The handler runs once on an arbitrary dispatch queue. A send to a dropped `Pending` fails
    // and is ignored.
    let handler = RcBlock::new(move |granted: Bool| {
        let _ = tx.send(if granted.as_bool() {
            Permission::Granted
        } else {
            Permission::Denied
        });
    });
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(kind, &handler) };
    pending
}

// Windows shows its privacy state only when a stream starts, so there is nothing to ask first.
#[cfg(windows)]
fn system_request(_media: Media) -> Pending {
    Pending::ready(Permission::Granted)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn system_request(_media: Media) -> Pending {
    Pending::ready(Permission::Denied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    /// Answers as scripted. Never touches the system.
    pub(crate) enum Script {
        Granted,
        Denied,
        Never,
    }

    struct Fake(Script);

    impl Requester for Fake {
        fn request(&self, _media: Media) -> Pending {
            match self.0 {
                Script::Granted => Pending::ready(Permission::Granted),
                Script::Denied => Pending::ready(Permission::Denied),
                Script::Never => Pending::channel().1,
            }
        }
    }

    #[test]
    fn granted_and_denied_answer_at_once() {
        assert_eq!(
            Fake(Script::Granted).request(Media::Camera).poll(),
            Some(Permission::Granted)
        );
        assert_eq!(
            Fake(Script::Denied).request(Media::Microphone).poll(),
            Some(Permission::Denied)
        );
    }

    #[test]
    fn a_late_answer_shows_only_when_it_comes() {
        let (tx, mut pending) = Pending::channel();
        assert_eq!(pending.poll(), None);
        assert_eq!(pending.wait(Duration::from_millis(10)), None);
        tx.send(Permission::Granted).unwrap();
        assert_eq!(pending.poll(), Some(Permission::Granted));
        // The answer stays after it was read.
        assert_eq!(pending.poll(), Some(Permission::Granted));
    }

    #[test]
    fn an_answer_that_never_comes_never_blocks_poll() {
        let mut pending = Fake(Script::Never).request(Media::Camera);
        // `Never` drops its sender here, which reads as a denial, not as a hang.
        assert_eq!(pending.poll(), Some(Permission::Denied));
        let (_keep, mut open) = Pending::channel();
        let start = std::time::Instant::now();
        for _ in 0..1000 {
            assert_eq!(open.poll(), None);
        }
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_dropped_pending_does_not_break_the_late_callback() {
        let (tx, pending) = Pending::channel();
        drop(pending);
        assert!(tx.send(Permission::Granted).is_err());
    }

    #[test]
    fn the_answer_may_come_from_another_thread() {
        let (tx, mut pending) = Pending::channel();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            let _ = tx.send(Permission::Denied);
        });
        assert_eq!(
            pending.wait(Duration::from_secs(2)),
            Some(Permission::Denied)
        );
    }

    #[test]
    fn listing_never_reaches_the_request_path() {
        let before = REAL_CALLS.load(Ordering::SeqCst);
        let _ = crate::list_devices_with_timeout(Duration::from_millis(500));
        assert_eq!(REAL_CALLS.load(Ordering::SeqCst), before);
    }
}
