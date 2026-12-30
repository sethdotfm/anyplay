//! The shared memory reader against the writer that the fake helper uses.

use anyplay_ndi_client::protocol::Shm;
use anyplay_ndi_client::shm::{FLAG_ALPHA, Ring, Writer};

fn name(tag: &str) -> String {
    format!("/apnt-{:x}-{tag}", std::process::id())
}

#[test]
fn ndi_shared_memory_gives_each_slot_once() {
    let (mut writer, shm) = Writer::create(&name("a"), 4, 16, 64, 2).unwrap();
    let mut ring = Ring::open(&shm).unwrap();
    assert_eq!((ring.picture_bytes(), ring.audio_channels()), (16, 2));
    let (mut picture, mut audio) = (Vec::new(), Vec::new());
    assert_eq!(ring.read(&mut picture, &mut audio), None);
    writer.write(&[1; 16], &[2; 24], 123, FLAG_ALPHA);
    let slot = ring.read(&mut picture, &mut audio).unwrap();
    assert_eq!(
        (slot.number, slot.timecode, slot.samples, slot.flags),
        (0, 123, 3, FLAG_ALPHA)
    );
    assert_eq!(
        (picture.as_slice(), audio.as_slice()),
        (&[1; 16][..], &[2; 24][..])
    );
    assert_eq!(ring.read(&mut picture, &mut audio), None);
}

#[test]
fn a_slow_ndi_reader_skips_to_the_newest_slot() {
    let (mut writer, shm) = Writer::create(&name("b"), 4, 4, 0, 0).unwrap();
    let mut ring = Ring::open(&shm).unwrap();
    for i in 0..9u8 {
        writer.write(&[i; 4], &[], i64::from(i), 0);
    }
    let (mut picture, mut audio) = (Vec::new(), Vec::new());
    let slot = ring.read(&mut picture, &mut audio).unwrap();
    assert_eq!((slot.number, picture[0]), (8, 8));
    assert_eq!(ring.read(&mut picture, &mut audio), None);
    assert_eq!(ring.dropped(), 5);
}

#[test]
fn ndi_shared_memory_that_does_not_fit_is_refused() {
    let (_writer, shm) = Writer::create(&name("c"), 4, 1024, 0, 0).unwrap();
    for size in [0, 63, 64, 128] {
        let cut = Shm {
            name: shm.name.clone(),
            size,
        };
        assert!(Ring::open(&cut).is_err(), "{size}");
    }
    let gone = Shm {
        name: name("none"),
        size: shm.size,
    };
    assert!(Ring::open(&gone).is_err());
    drop(_writer);
    assert!(Ring::open(&shm).is_err(), "the writer takes the name away");
}
