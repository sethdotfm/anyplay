use anyplay_decklink_client::protocol::*;

fn mode(id: &str, w: u32, h: u32, num: u32, den: u32) -> ModeInfo {
    ModeInfo {
        id: id.into(),
        width: w,
        height: h,
        fps_num: num,
        fps_den: den,
        interlaced: false,
    }
}

fn every_message() -> Vec<Message> {
    let version = Version { major: 1, minor: 0 };
    let device = DeviceInfo {
        id: "card0".into(),
        name: "DeckLink Duo 2".into(),
        input: true,
        output: true,
        key_fill: false,
        modes: vec![mode("Hp59", 1920, 1080, 60000, 1001)],
        audio_channels: 16,
    };
    let shm = Shm {
        name: "/anyplay-dl-1".into(),
        size: 4096,
    };
    vec![
        Message::Hello {
            version,
            helper: Some("anyplay-decklink 1.0".into()),
            app: None,
            driver: Some(true),
        },
        Message::Hello {
            version,
            helper: None,
            app: Some("anyplay 0.1.0".into()),
            driver: None,
        },
        Message::ListDevices,
        Message::Devices {
            devices: vec![device],
        },
        Message::OpenInput {
            device: "card0".into(),
            mode: "Hp59".into(),
            audio_channels: 8,
        },
        Message::OpenOutput {
            device: "card0".into(),
            mode: "Hp59".into(),
            key_fill: true,
        },
        Message::Opened {
            role: Role::Input,
            shm,
            width: 1920,
            height: 1080,
            fps_num: 60000,
            fps_den: 1001,
            audio_channels: 8,
            sample_rate: 48000,
        },
        Message::SetMode {
            mode: "Hp50".into(),
        },
        Message::Start,
        Message::Stop,
        Message::Status {
            state: State::NoSignal,
            dropped: 3,
        },
        Message::Timecode {
            hours: 1,
            minutes: 2,
            seconds: 3,
            frames: 4,
            drop_frame: true,
        },
        Message::Error {
            code: ErrorCode::NoDriver,
            reason: "Desktop Video is not installed".into(),
        },
        Message::Close,
        Message::Bye,
    ]
}

#[test]
fn protocol_roundtrips_every_message() {
    for message in every_message() {
        let line = encode(&message);
        assert!(line.ends_with('\n'), "{line:?}");
        assert_eq!(line.matches('\n').count(), 1, "one line: {line:?}");
        assert_eq!(decode(&line).unwrap(), message, "{line}");
    }
}

#[test]
fn a_mode_rate_is_the_exact_fraction() {
    let fps = mode("Hp59", 1920, 1080, 60000, 1001).fps();
    assert!((fps - 59.94006).abs() < 1e-5, "{fps}");
    // A card that reports no divisor must not give an infinite rate.
    assert_eq!(mode("x", 1, 1, 25, 0).fps(), 25.0);
}

/// The helper is C++ and writes and matches this text by hand, so a renamed tag or field breaks
/// it while the Rust side still agrees with itself.
#[test]
fn protocol_text_is_what_the_cpp_helper_reads_and_writes() {
    let text = [
        r#"{"type":"hello","version":{"major":1,"minor":0},"helper":"anyplay-decklink 1.0","driver":true}"#,
        r#"{"type":"hello","version":{"major":1,"minor":0},"app":"anyplay 0.1.0"}"#,
        r#"{"type":"list_devices"}"#,
        r#"{"type":"devices","devices":[{"id":"card0","name":"DeckLink Duo 2","input":true,"output":true,"key_fill":false,"modes":[{"id":"Hp59","width":1920,"height":1080,"fps_num":60000,"fps_den":1001,"interlaced":false}],"audio_channels":16}]}"#,
        r#"{"type":"open_input","device":"card0","mode":"Hp59","audio_channels":8}"#,
        r#"{"type":"open_output","device":"card0","mode":"Hp59","key_fill":true}"#,
        r#"{"type":"opened","role":"input","shm":{"name":"/anyplay-dl-1","size":4096},"width":1920,"height":1080,"fps_num":60000,"fps_den":1001,"audio_channels":8,"sample_rate":48000}"#,
        r#"{"type":"set_mode","mode":"Hp50"}"#,
        r#"{"type":"start"}"#,
        r#"{"type":"stop"}"#,
        r#"{"type":"status","state":"no_signal","dropped":3}"#,
        r#"{"type":"timecode","hours":1,"minutes":2,"seconds":3,"frames":4,"drop_frame":true}"#,
        r#"{"type":"error","code":"no_driver","reason":"Desktop Video is not installed"}"#,
        r#"{"type":"close"}"#,
        r#"{"type":"bye"}"#,
    ];
    let messages = every_message();
    assert_eq!(messages.len(), text.len());
    for (message, line) in messages.iter().zip(text) {
        assert_eq!(encode(message).trim_end(), line);
    }
}

#[test]
fn protocol_ignores_fields_and_messages_it_does_not_know() {
    let line = r#"{"type":"status","state":"running","dropped":0,"added_in_1_1":true}"#;
    assert_eq!(
        decode(line).unwrap(),
        Message::Status {
            state: State::Running,
            dropped: 0
        }
    );
    assert_eq!(
        decode(r#"{"type":"from_the_future","x":1}"#).unwrap(),
        Message::Unknown
    );
}

#[test]
fn protocol_refuses_garbage_and_long_lines() {
    assert!(decode("not json").is_err());
    assert!(decode("{}").is_err());
    let long = format!(
        r#"{{"type":"error","code":"io","reason":"{}"}}"#,
        "x".repeat(MAX_LINE)
    );
    assert!(decode(&long).is_err());
}

#[test]
fn protocol_refuses_a_major_version_mismatch() {
    let ours = Version { major: 1, minor: 2 };
    assert!(ours.accepts(Version { major: 1, minor: 0 }));
    assert!(ours.accepts(Version { major: 1, minor: 9 }));
    let err = ours.check(Version { major: 2, minor: 0 }).unwrap_err();
    assert!(err.contains('2') && err.contains('1'), "{err}");
    assert!(ours.check(Version { major: 0, minor: 9 }).is_err());
    assert!(ours.check(Version { major: 1, minor: 5 }).is_ok());
    assert_eq!(PROTOCOL_VERSION.major, 1);
}

#[test]
fn shared_memory_header_roundtrips_and_checks_magic() {
    let header = ShmHeader {
        slots: 4,
        picture_bytes: 1920 * 1080 * 4,
        audio_bytes: 8 * 4 * 1602,
        audio_channels: 8,
        written: 10,
        read: 7,
        dropped: 1,
    };
    let bytes = header.to_bytes();
    assert_eq!(bytes.len(), SHM_HEADER_LEN);
    assert_eq!(&bytes[..4], b"APDL");
    assert_eq!(ShmHeader::from_bytes(&bytes).unwrap(), header);
    // The C++ side has the same offsets.
    let u32_at = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
    let u64_at = |i: usize| u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
    assert_eq!([4, 8, 12, 16, 20].map(u32_at), [1, 4, 8_294_400, 51_264, 8]);
    assert_eq!([24, 32, 40].map(u64_at), [10, 7, 1]);
    let mut bad = bytes;
    bad[0] = b'X';
    assert!(ShmHeader::from_bytes(&bad).is_err());
    let mut newer = bytes;
    newer[4] = 2;
    let err = ShmHeader::from_bytes(&newer).unwrap_err();
    assert!(err.contains("layout 2"), "{err}");
    assert!(ShmHeader::from_bytes(&bytes[..10]).is_err());
}

#[test]
fn shared_memory_reader_skips_to_the_newest_slot_when_behind() {
    let mut h = ShmHeader {
        slots: 4,
        picture_bytes: 16,
        audio_bytes: 8,
        audio_channels: 2,
        written: 3,
        read: 1,
        dropped: 0,
    };
    assert_eq!(h.next_slot(), Some(1));
    h.written = 5; // every slot is new, and none is lost yet
    assert_eq!((h.next_slot(), h.dropped_if_skipped()), (Some(1), 0));
    h.written = 10; // 9 behind with 4 slots
    assert_eq!(h.next_slot(), Some(9));
    assert_eq!(h.dropped_if_skipped(), 8);
    h.read = 10;
    assert_eq!(h.next_slot(), None);
    (h.slots, h.read) = (0, 1);
    assert_eq!(h.next_slot(), None, "an area without slots has no picture");
}

#[test]
fn shared_memory_slots_follow_the_header_and_wrap() {
    let h = ShmHeader {
        slots: 4,
        picture_bytes: 1000,
        audio_bytes: 24,
        audio_channels: 2,
        written: 0,
        read: 0,
        dropped: 0,
    };
    let at = [0, 1, 3, 4, 9].map(|n| h.slot_offset(n));
    assert_eq!(at, [64, 1088, 3136, 64, 1088]);
}
