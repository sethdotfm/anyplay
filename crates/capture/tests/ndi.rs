//! NDI sources in the device list (ticket 123).

use anyplay_capture::{AudioInput, Camera, Devices, Mode, Permission, ndi};
use anyplay_ndi_client::protocol::SourceInfo;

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

/// As discovery reports them: unsorted, two computers.
fn sources() -> Vec<SourceInfo> {
    [
        "STUDIO-PC (Camera 2)",
        "EDIT-MAC (Program)",
        "STUDIO-PC (Camera 1)",
    ]
    .into_iter()
    .map(|n| SourceInfo {
        name: n.into(),
        url: None,
    })
    .collect()
}

#[test]
fn ndi_sources_show_grouped_in_the_device_list() {
    let devices = ndi::merge(webcam(), &sources());
    let names: Vec<&str> = devices.cameras.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "FaceTime HD Camera",
            "NDI  \u{2009}  EDIT-MAC  \u{2009}  Program",
            "NDI  \u{2009}  STUDIO-PC  \u{2009}  Camera 1",
            "NDI  \u{2009}  STUDIO-PC  \u{2009}  Camera 2",
        ],
        "after the cameras, grouped by computer, sorted inside a group"
    );
    let first = &devices.cameras[1];
    assert!(ndi::is_ndi(first));
    assert!(!ndi::is_ndi(&devices.cameras[0]));
    assert_eq!(ndi::source_name(first), Some("EDIT-MAC (Program)"));
    assert!(
        first.modes.is_empty(),
        "the sender sets the format, so no mode list"
    );
    assert_eq!(devices.camera_permission, Permission::Granted);
    assert_eq!(ndi::merge(webcam(), &[]), webcam());
}

#[test]
fn ndi_audio_shows_as_an_audio_input() {
    let devices = ndi::merge(webcam(), &sources());
    assert_eq!(devices.audio_inputs.len(), 4);
    let audio = &devices.audio_inputs[1];
    assert_eq!(
        audio.name,
        "NDI  \u{2009}  EDIT-MAC  \u{2009}  Program  \u{2009}  AUDIO"
    );
    // Same id as the source, so pairing picks the source's own audio.
    assert_eq!(audio.unique_id, devices.cameras[1].unique_id);
}
