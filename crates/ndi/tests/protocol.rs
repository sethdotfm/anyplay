//! The NDI messages on the control pipe of ADR 0013.

use anyplay_ndi_client::protocol::*;

fn every_message() -> Vec<Message> {
    let format = Format {
        codec: Codec::Hx,
        width: 1920,
        height: 1080,
        fps_num: 60000,
        fps_den: 1001,
        progressive: true,
        audio_channels: 2,
        sample_rate: 48000,
        bandwidth: Bandwidth::Highest,
    };
    vec![
        Message::Hello {
            version: PROTOCOL_VERSION,
            helper: Some("anyplay-ndi 1.0.0 (NDI 6.1)".into()),
            app: None,
            runtime: Some(true),
        },
        Message::Hello {
            version: PROTOCOL_VERSION,
            helper: None,
            app: Some("anyplay 0.1.0".into()),
            runtime: None,
        },
        Message::ListSources,
        Message::Sources {
            sources: vec![SourceInfo {
                name: "STUDIO-PC (Camera 1)".into(),
                url: Some("192.168.1.20:5961".into()),
            }],
        },
        Message::OpenSource {
            name: "STUDIO-PC (Camera 1)".into(),
            bandwidth: Bandwidth::Highest,
        },
        Message::Opened {
            shm: Shm {
                name: "/anyplay-ndi-1".into(),
                size: 1 << 24,
            },
            format,
        },
        Message::Format { format },
        Message::Timecode {
            ticks: 36_000_000_000,
        },
        Message::Status {
            state: State::Running,
            dropped: 3,
        },
        Message::Error {
            code: ErrorCode::NoDriver,
            reason: "The NDI runtime is not installed.".into(),
        },
        Message::Close,
        Message::Bye,
    ]
}

#[test]
fn ndi_protocol_roundtrips_every_message() {
    for m in every_message() {
        let line = encode(&m);
        assert!(line.ends_with('\n') && !line[..line.len() - 1].contains('\n'));
        assert_eq!(decode(&line).unwrap(), m, "{line}");
    }
    // A type from a newer minor version is skipped, not an error.
    assert_eq!(
        decode(r#"{"type":"tally","on_program":true}"#).unwrap(),
        Message::Unknown
    );
    assert!(decode("{not json").is_err());
}

#[test]
fn ndi_protocol_refuses_a_major_version_mismatch() {
    let newer = Version {
        major: PROTOCOL_VERSION.major + 1,
        minor: 0,
    };
    let reason = PROTOCOL_VERSION.check(newer).unwrap_err();
    assert!(reason.contains("Install the plugin again"), "{reason}");
    let minor = Version {
        major: PROTOCOL_VERSION.major,
        minor: PROTOCOL_VERSION.minor + 4,
    };
    assert!(PROTOCOL_VERSION.check(minor).is_ok());
}

#[test]
fn ndi_source_names_split_into_host_and_source() {
    let s = SourceInfo {
        name: "STUDIO-PC (Camera 1 (wide))".into(),
        url: None,
    };
    assert_eq!(s.host(), "STUDIO-PC");
    assert_eq!(s.source(), "Camera 1 (wide)");
    let bare = SourceInfo {
        name: "odd name".into(),
        url: None,
    };
    assert_eq!((bare.host(), bare.source()), ("odd name", "odd name"));
}
