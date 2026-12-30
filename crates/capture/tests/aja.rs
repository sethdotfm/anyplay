//! AJA card inputs in the device list (ticket 122), through the fake card layer.

use anyplay_aja::{CardInfo, CardLayer, Fake, Listing, ModeInfo, NoDriver};
use anyplay_capture::{AudioInput, Camera, Devices, Mode, Permission, aja};

fn mode(id: &str, w: u32, h: u32, num: u32, den: u32, interlaced: bool) -> ModeInfo {
    ModeInfo {
        id: id.into(),
        width: w,
        height: h,
        fps_num: num,
        fps_den: den,
        interlaced,
    }
}

/// What a card may report: unsorted, an interlaced twin of a progressive mode, a repeat.
fn kona(inputs: u32) -> CardInfo {
    CardInfo {
        serial: "00T12345".into(),
        name: "KONA 5".into(),
        inputs,
        modes: vec![
            mode("720p50", 1280, 720, 50, 1, false),
            mode("1080i59.94", 1920, 1080, 30000, 1001, true),
            mode("1080p25", 1920, 1080, 25, 1, false),
            mode("1080p29.97", 1920, 1080, 30000, 1001, false),
            mode("1080p29.97", 1920, 1080, 30000, 1001, false),
            mode("2160p50", 3840, 2160, 50, 1, false),
        ],
        audio_channels: 16,
    }
}

fn webcam() -> Devices {
    Devices {
        cameras: vec![Camera {
            name: "FaceTime HD Camera".into(),
            unique_id: "cam-1".into(),
            modes: vec![Mode {
                width: 1280,
                height: 720,
                fps: 30.0,
                format: None,
            }],
        }],
        audio_inputs: vec![AudioInput {
            name: "MacBook Pro Microphone".into(),
            unique_id: "mic-1".into(),
        }],
        camera_permission: Permission::Granted,
        audio_permission: Permission::Granted,
        busy: Vec::new(),
    }
}

#[test]
fn aja_inputs_show_in_the_device_list() {
    let fake = Fake::with_cards(vec![kona(1)]);
    let devices = aja::merge(webcam(), &fake.list());
    assert_eq!(devices.cameras.len(), 2);
    assert_eq!(devices.cameras[0].unique_id, "cam-1", "cameras stay first");
    let card = &devices.cameras[1];
    assert_eq!(card.name, "KONA 5");
    assert!(aja::is_aja(card));
    assert!(!aja::is_aja(&devices.cameras[0]));
    assert_eq!(aja::input_of(card), Some(("00T12345", 0)));
    // A card needs no camera permission, so the system's answer stays.
    assert_eq!(devices.camera_permission, Permission::Granted);
}

#[test]
fn aja_modes_are_the_cards_modes_sorted_like_cameras() {
    let devices = aja::merge(webcam(), &Listing::Cards(vec![kona(1)]));
    let got: Vec<(u32, u32, f64)> = devices.cameras[1]
        .modes
        .iter()
        .map(|m| (m.width, m.height, m.fps))
        .collect();
    let ntsc = 30000.0 / 1001.0;
    assert_eq!(
        got,
        vec![
            (3840, 2160, 50.0),
            (1920, 1080, ntsc),
            (1920, 1080, 25.0),
            (1280, 720, 50.0),
        ],
        "largest first, then fastest, no repeat, only the card's own modes"
    );
    // The progressive mode is the one that opens for 1080 at 29.97.
    let card = kona(1);
    let m = devices.cameras[1].modes[1];
    assert_eq!(aja::mode_id(&card, m), Some("1080p29.97"));
    let absent = Mode {
        width: 640,
        height: 480,
        fps: 30.0,
        format: None,
    };
    assert_eq!(aja::mode_id(&card, absent), None);
}

#[test]
fn aja_30_and_29_97_open_their_own_format() {
    let mut card = kona(1);
    card.modes = vec![
        mode("1080p30", 1920, 1080, 30, 1, false),
        mode("1080p29.97", 1920, 1080, 30000, 1001, false),
    ];
    let devices = aja::merge(webcam(), &Listing::Cards(vec![card.clone()]));
    let ids: Vec<_> = devices.cameras[1]
        .modes
        .iter()
        .map(|m| aja::mode_id(&card, *m))
        .collect();
    assert_eq!(ids, [Some("1080p30"), Some("1080p29.97")]);
}

#[test]
fn aja_card_with_two_inputs_shows_two_entries() {
    let devices = aja::merge(webcam(), &Listing::Cards(vec![kona(2)]));
    let names: Vec<&str> = devices.cameras[1..]
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, ["KONA 5 \u{b7} IN 1", "KONA 5 \u{b7} IN 2"]);
    assert_eq!(aja::input_of(&devices.cameras[2]), Some(("00T12345", 1)));
    assert_ne!(devices.cameras[1].unique_id, devices.cameras[2].unique_id);
}

#[test]
fn aja_embedded_audio_shows_as_an_audio_input() {
    let devices = aja::merge(webcam(), &Listing::Cards(vec![kona(1)]));
    assert_eq!(devices.audio_inputs.len(), 2);
    let audio = &devices.audio_inputs[1];
    assert_eq!(audio.name, "KONA 5 \u{b7} SDI AUDIO \u{b7} 16 CH");
    // The pairing memory pairs the card's audio with the card by id.
    assert_eq!(audio.unique_id, devices.cameras[1].unique_id);

    let mut silent = kona(1);
    silent.audio_channels = 0;
    let devices = aja::merge(webcam(), &Listing::Cards(vec![silent]));
    assert_eq!(
        devices.audio_inputs.len(),
        1,
        "no audio input without channels"
    );
}

#[test]
fn no_aja_driver_shows_no_aja_inputs() {
    let mut without = Fake::with_cards(vec![kona(1)]);
    without.driver = false;
    for listing in [without.list(), NoDriver.list()] {
        let devices = aja::merge(webcam(), &listing);
        assert_eq!(devices, webcam(), "the list is the system list, unchanged");
    }
}
