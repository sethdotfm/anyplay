//! The per-user registry of running windows (ADR 0007): each instance registers, and Cmd+Q
//! sends QUIT to the others.

use anyplay_app::ipc::Registry;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// A registry that no other test and no real window shares.
fn registry(test: &str) -> Registry {
    Registry::named(&format!("t{}-{test}", std::process::id()))
}

fn counter() -> (Arc<AtomicUsize>, impl Fn() + Send + 'static) {
    let n = Arc::new(AtomicUsize::new(0));
    let c = n.clone();
    (n, move || {
        c.fetch_add(1, Ordering::SeqCst);
    })
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let t0 = Instant::now();
    while !done() {
        assert!(t0.elapsed() < Duration::from_secs(5), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn instance_registers_and_unregisters_with_the_ipc() {
    let reg = registry("reg");
    assert!(reg.instances().is_empty());
    let (_, on_quit) = counter();
    let a = reg.register("a", on_quit).expect("registers");
    assert_eq!(reg.instances(), ["a"]);
    let (_, on_quit) = counter();
    let b = reg.register("b", on_quit).expect("registers");
    assert_eq!(reg.instances(), ["a", "b"]);
    drop(a);
    assert_eq!(reg.instances(), ["b"], "a closed window leaves the list");
    drop(b);
    assert!(reg.instances().is_empty());
}

#[test]
fn quit_message_closes_every_other_instance() {
    let reg = registry("quit");
    let (a_quits, on_a) = counter();
    let (b_quits, on_b) = counter();
    let (c_quits, on_c) = counter();
    let a = reg.register("a", on_a).unwrap();
    let _b = reg.register("b", on_b).unwrap();
    let _c = reg.register("c", on_c).unwrap();

    assert_eq!(reg.quit_others("a"), 2, "two others were told");
    wait_for("b and c get QUIT", || {
        b_quits.load(Ordering::SeqCst) == 1 && c_quits.load(Ordering::SeqCst) == 1
    });
    // The sender is not told, and no one is told twice.
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(a_quits.load(Ordering::SeqCst), 0);
    assert_eq!(b_quits.load(Ordering::SeqCst), 1);
    assert_eq!(c_quits.load(Ordering::SeqCst), 1);
    drop(a);
}

#[test]
fn quit_with_no_other_instance_tells_no_one() {
    let reg = registry("alone");
    let (_, on_quit) = counter();
    let _a = reg.register("a", on_quit).unwrap();
    assert_eq!(reg.quit_others("a"), 0);
}

#[test]
fn an_unknown_message_does_nothing() {
    let reg = registry("noise");
    let (quits, on_quit) = counter();
    let _a = reg.register("a", on_quit).unwrap();
    assert!(reg.send("a", "HELLO\n").is_ok());
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(quits.load(Ordering::SeqCst), 0);
}

/// A window that was killed leaves its socket file. The list drops it and the file goes.
#[cfg(unix)]
#[test]
fn a_dead_instance_leaves_the_list() {
    let reg = registry("dead");
    let (_, on_quit) = counter();
    let _a = reg.register("a", on_quit).unwrap();
    let stale = reg.path_of("ghost");
    // Bind and drop the listener: the file stays and nothing answers.
    drop(std::os::unix::net::UnixListener::bind(&stale).unwrap());
    assert!(stale.exists());
    assert_eq!(reg.instances(), ["a"]);
    assert!(!stale.exists(), "the stale file is removed");
    assert_eq!(reg.quit_others("a"), 0);
}

/// macOS removes files from the temporary folder that no one used for some days.
#[cfg(unix)]
#[test]
fn close_returns_when_the_socket_file_is_gone() {
    let reg = registry("cleaned");
    let (_, on_quit) = counter();
    let a = reg.register("a", on_quit).unwrap();
    std::fs::remove_file(reg.path_of("a")).unwrap();
    let closed = Arc::new(AtomicUsize::new(0));
    let done = closed.clone();
    std::thread::spawn(move || {
        drop(a);
        done.fetch_add(1, Ordering::SeqCst);
    });
    wait_for("the window closes", || closed.load(Ordering::SeqCst) == 1);
}
