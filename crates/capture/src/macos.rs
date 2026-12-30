//! AVFoundation backend. Reads device lists and authorization status only. It must never call
//! the access request, which is the one call that shows the system prompt.

use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio, AVMediaTypeVideo,
};
use objc2_core_media::CMVideoFormatDescriptionGetDimensions;
use objc2_foundation::NSString;

use crate::modes::{avf_format, listed};
use crate::{AudioInput, Camera, Devices, Mode, Permission};

pub(crate) fn list() -> Devices {
    let video = unsafe { AVMediaTypeVideo }.expect("AVMediaTypeVideo is always linked");
    let audio = unsafe { AVMediaTypeAudio }.expect("AVMediaTypeAudio is always linked");
    // The older call keeps FFmpeg's device order, and it lists without opening anything.
    #[allow(deprecated)]
    let (video_devices, audio_devices) = unsafe {
        (
            AVCaptureDevice::devicesWithMediaType(video),
            AVCaptureDevice::devicesWithMediaType(audio),
        )
    };
    let busy = video_devices
        .iter()
        // A read of a property: it does not open the device or ask for access.
        .filter(|d| unsafe { d.isInUseByAnotherApplication() })
        .map(|d| text(unsafe { d.uniqueID() }))
        .collect();
    Devices {
        busy,
        cameras: video_devices.iter().map(|d| camera(&d)).collect(),
        audio_inputs: audio_devices
            .iter()
            .map(|d| AudioInput {
                name: text(unsafe { d.localizedName() }),
                unique_id: text(unsafe { d.uniqueID() }),
            })
            .collect(),
        camera_permission: permission(unsafe {
            AVCaptureDevice::authorizationStatusForMediaType(video)
        }),
        audio_permission: permission(unsafe {
            AVCaptureDevice::authorizationStatusForMediaType(audio)
        }),
    }
}

fn camera(device: &AVCaptureDevice) -> Camera {
    let mut modes = Vec::new();
    for format in unsafe { device.formats() }.iter() {
        let description = unsafe { format.formatDescription() };
        let dims = unsafe { CMVideoFormatDescriptionGetDimensions(&description) };
        let format_code = avf_format(unsafe { description.media_sub_type() });
        let (Ok(width), Ok(height)) = (u32::try_from(dims.width), u32::try_from(dims.height))
        else {
            continue;
        };
        for range in unsafe { format.videoSupportedFrameRateRanges() }.iter() {
            // FFmpeg opens a rate only when it is the top of a range (avfoundation.m,
            // configure_video_device), so the lower end is not offered.
            let fps = unsafe { range.maxFrameRate() };
            if fps > 0.0 {
                modes.push(Mode {
                    width,
                    height,
                    fps,
                    format: format_code,
                });
            }
        }
    }
    Camera {
        name: text(unsafe { device.localizedName() }),
        unique_id: text(unsafe { device.uniqueID() }),
        modes: listed(modes),
    }
}

fn text(s: objc2::rc::Retained<NSString>) -> String {
    s.to_string()
}

pub(crate) fn permission(status: AVAuthorizationStatus) -> Permission {
    match status {
        AVAuthorizationStatus::Authorized => Permission::Granted,
        AVAuthorizationStatus::NotDetermined => Permission::NotDetermined,
        // Restricted and any status that a future macOS adds both mean "do not open".
        _ => Permission::Denied,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_maps_to_permission() {
        assert_eq!(
            permission(AVAuthorizationStatus::NotDetermined),
            Permission::NotDetermined
        );
        assert_eq!(
            permission(AVAuthorizationStatus::Restricted),
            Permission::Denied
        );
        assert_eq!(
            permission(AVAuthorizationStatus::Denied),
            Permission::Denied
        );
        assert_eq!(
            permission(AVAuthorizationStatus::Authorized),
            Permission::Granted
        );
        assert_eq!(permission(AVAuthorizationStatus(99)), Permission::Denied);
    }
}
