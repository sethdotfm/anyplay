//! The release steps of SPEC 10.2. Close, open-over, window close, device loss and every read
//! or playback error come here, so the order is written once.

use crate::session::Player;
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;
use std::time::Duration;

/// Steps 1 to 5. `kill_children` is step 1: it returns when every child has exited. The player
/// does steps 2 to 4 (`Player::release`, which ends in `destroy_on_release_thread`). Step 5 drops
/// the results. Returns the release thread, which the caller reaps or waits for at window close.
pub fn run(
    kill_children: impl FnOnce(),
    player: Option<Box<dyn Player>>,
    drop_results: impl FnOnce(),
) -> Option<JoinHandle<()>> {
    kill_children();
    let handle = player.and_then(|p| p.release());
    drop_results();
    handle
}

/// Steps 3 and 4 on their own thread, so that a slow share cannot freeze the window. The render
/// context frees on the GL thread first: `freed` says when it has, and the core is not destroyed
/// before that, or after `wait` if the GL thread never answers.
pub fn destroy_on_release_thread(
    freed: Option<Receiver<()>>,
    wait: Duration,
    destroy: impl FnOnce() + Send + 'static,
) -> Option<JoinHandle<()>> {
    std::thread::Builder::new()
        .name("anyplay-release".into())
        .spawn(move || {
            if let Some(rx) = freed {
                let _ = rx.recv_timeout(wait);
            }
            destroy();
        })
        .ok()
}
