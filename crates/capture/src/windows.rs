//! DirectShow backend. The pure naming and mode rules sit outside `com` so the fast group tests
//! them on macOS. Only a person with a camera on a PC can check the COM part (see docs/VERIFICATION.md).

#[cfg(windows)]
use crate::modes::{Offer, dshow_subtype_is_raw, listed};
use crate::{Camera, Mode, normalize_modes};

/// The `@device_pnp_...` name that FFmpeg's dshow input lists as "Alternative name".
/// FFmpeg turns each `:` into `_` because it uses `:` between the video and audio parts of the
/// URL, so a display name must go through the same change to match. This name is stable, it is
/// unique when two cameras share a friendly name, and it never holds a colon.
#[allow(dead_code)]
pub(crate) fn alternative_name(moniker_display_name: &str) -> String {
    moniker_display_name.replace(':', "_")
}

/// Modes from one stream capability. DirectShow gives frame intervals in 100 ns units, and the
/// longest interval is the lowest rate. A zero or negative interval is a driver that left it unset.
#[allow(dead_code)]
pub(crate) fn modes_from_caps(
    width: i32,
    height: i32,
    min_interval: i64,
    max_interval: i64,
) -> Vec<Mode> {
    let (Ok(width), Ok(height)) = (u32::try_from(width), u32::try_from(height)) else {
        return Vec::new();
    };
    if width == 0 || height == 0 {
        return Vec::new();
    }
    [min_interval, max_interval]
        .into_iter()
        .filter(|i| *i > 0)
        .map(|i| Mode {
            width,
            height,
            fps: 1.0e7 / i as f64,
        })
        .collect()
}

/// A camera whose mode listing failed still appears, with no modes.
#[allow(dead_code)]
pub(crate) fn camera(name: String, alternative: String, modes: Option<Vec<Mode>>) -> Camera {
    Camera {
        name,
        unique_id: alternative,
        modes: normalize_modes(modes.unwrap_or_default()),
    }
}

#[cfg(windows)]
pub(crate) use com::list;

#[cfg(windows)]
mod com {
    use ::windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use ::windows::Win32::Media::DirectShow::{
        IAMStreamConfig, IBaseFilter, ICreateDevEnum, PINDIR_OUTPUT, VIDEO_STREAM_CONFIG_CAPS,
    };
    use ::windows::Win32::Media::MediaFoundation::{
        AM_MEDIA_TYPE, CLSID_AudioInputDeviceCategory, CLSID_SystemDeviceEnum,
        CLSID_VideoInputDeviceCategory, FORMAT_VideoInfo, VIDEOINFOHEADER,
    };
    use ::windows::Win32::System::Com::StructuredStorage::IPropertyBag;
    use ::windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize, CreateBindCtx, IEnumMoniker, IMoniker,
    };
    use ::windows::Win32::System::Variant::VARIANT;
    use ::windows::core::{BSTR, GUID, Interface, w};

    use super::{Offer, alternative_name, camera, dshow_subtype_is_raw, listed, modes_from_caps};
    use crate::{AudioInput, Devices, Permission};

    struct ComGuard(bool);

    impl ComGuard {
        fn new() -> ComGuard {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            // A thread already in another apartment keeps its mode, and we must not undo it.
            ComGuard(hr.is_ok() && hr != RPC_E_CHANGED_MODE)
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    struct Entry {
        friendly: String,
        alternative: String,
        moniker: IMoniker,
    }

    pub(crate) fn list() -> Devices {
        let _com = ComGuard::new();
        let cameras = entries(&CLSID_VideoInputDeviceCategory)
            .into_iter()
            .map(|e| {
                let modes = modes(&e.moniker).map(listed);
                camera(e.friendly, e.alternative, modes)
            })
            .collect();
        let audio_inputs = entries(&CLSID_AudioInputDeviceCategory)
            .into_iter()
            .map(|e| AudioInput {
                name: e.friendly,
                unique_id: e.alternative,
            })
            .collect();
        // Windows has no per-app prompt at list time, and the privacy setting shows up when the
        // stream starts. Granted here means "not known to be blocked".
        Devices {
            cameras,
            audio_inputs,
            camera_permission: Permission::Granted,
            audio_permission: Permission::Granted,
        }
    }

    fn entries(category: &GUID) -> Vec<Entry> {
        try_entries(category).unwrap_or_default()
    }

    fn try_entries(category: &GUID) -> ::windows::core::Result<Vec<Entry>> {
        let devenum: ICreateDevEnum =
            unsafe { CoCreateInstance(&CLSID_SystemDeviceEnum, None, CLSCTX_INPROC_SERVER)? };
        let mut enumerator: Option<IEnumMoniker> = None;
        unsafe { devenum.CreateClassEnumerator(category, &mut enumerator, 0)? };
        // S_FALSE with no enumerator means the category is empty.
        let Some(enumerator) = enumerator else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        loop {
            let mut slot = [None];
            let mut fetched = 0u32;
            let hr = unsafe { enumerator.Next(&mut slot, Some(&mut fetched)) };
            let Some(moniker) = slot[0].take().filter(|_| hr.0 == 0 && fetched == 1) else {
                break;
            };
            if let Some((friendly, alternative)) = names(&moniker) {
                out.push(Entry {
                    friendly,
                    alternative,
                    moniker,
                });
            }
        }
        Ok(out)
    }

    fn names(moniker: &IMoniker) -> Option<(String, String)> {
        unsafe {
            let ctx = CreateBindCtx(0).ok()?;
            let display = moniker.GetDisplayName(&ctx, None).ok()?;
            let text = display.to_string();
            CoTaskMemFree(Some(display.0 as *const _));
            let alternative = alternative_name(&text.ok()?);
            let bag: IPropertyBag = moniker.BindToStorage(&ctx, None).ok()?;
            let mut var = VARIANT::default();
            bag.Read(w!("FriendlyName"), &mut var, None).ok()?;
            let friendly = String::from_utf16_lossy(&BSTR::try_from(&var).ok()?);
            Some((friendly, alternative))
        }
    }

    /// `None` when the device cannot be bound or has no stream configuration.
    fn modes(moniker: &IMoniker) -> Option<Vec<Offer>> {
        unsafe {
            let filter: IBaseFilter = moniker.BindToObject(None, None).ok()?;
            let pins = filter.EnumPins().ok()?;
            loop {
                let mut slot = [None];
                let mut fetched = 0u32;
                let hr = pins.Next(&mut slot, Some(&mut fetched));
                let pin = slot[0].take().filter(|_| hr.0 == 0 && fetched == 1)?;
                if pin.QueryDirection().ok()? != PINDIR_OUTPUT {
                    continue;
                }
                if let Ok(config) = pin.cast::<IAMStreamConfig>() {
                    return stream_modes(&config);
                }
            }
        }
    }

    unsafe fn stream_modes(config: &IAMStreamConfig) -> Option<Vec<Offer>> {
        let (mut count, mut size) = (0i32, 0i32);
        unsafe { config.GetNumberOfCapabilities(&mut count, &mut size).ok()? };
        if size as usize != size_of::<VIDEO_STREAM_CONFIG_CAPS>() {
            return None;
        }
        let mut modes = Vec::new();
        for i in 0..count {
            let mut caps = std::mem::MaybeUninit::<VIDEO_STREAM_CONFIG_CAPS>::zeroed();
            let mut media: *mut AM_MEDIA_TYPE = std::ptr::null_mut();
            if unsafe { config.GetStreamCaps(i, &mut media, caps.as_mut_ptr() as *mut u8) }.is_err()
                || media.is_null()
            {
                continue;
            }
            let caps = unsafe { caps.assume_init() };
            let mt = unsafe { &*media };
            if mt.formattype == FORMAT_VideoInfo
                && mt.pbFormat as usize != 0
                && mt.cbFormat as usize >= size_of::<VIDEOINFOHEADER>()
            {
                let header = unsafe { &*(mt.pbFormat as *const VIDEOINFOHEADER) };
                // FFmpeg's dshow input opens raw frames unless told a codec, so a size that
                // only a compressed subtype offers fails to open.
                let raw = dshow_subtype_is_raw(mt.subtype.data1);
                modes.extend(
                    modes_from_caps(
                        header.bmiHeader.biWidth,
                        header.bmiHeader.biHeight.abs(),
                        caps.MinFrameInterval,
                        caps.MaxFrameInterval,
                    )
                    .into_iter()
                    .map(|mode| Offer { mode, raw }),
                );
            }
            // The media type and its format block belong to us.
            unsafe {
                CoTaskMemFree(Some(mt.pbFormat as *const _));
                CoTaskMemFree(Some(media as *const _));
            }
        }
        Some(modes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alternative_name_has_no_colon() {
        let alt = alternative_name(r"@device:pnp:\\?\usb#vid_046d&pid_0825#6&1a#{65e8773d}\global");
        assert_eq!(
            alt,
            r"@device_pnp_\\?\usb#vid_046d&pid_0825#6&1a#{65e8773d}\global"
        );
        assert!(!alt.contains(':'));
    }

    #[test]
    fn alternative_name_passes_the_dshow_url_check() {
        use crate::url::{Device, Platform, device_url};
        let alt =
            alternative_name(r"@device:cm:{33D9A762-90C8-11D0-BD43-00A0C911CE86}\wave:Mic: A");
        let url = device_url(
            Platform::Windows,
            Some(Device {
                name: &alt,
                index: 0,
            }),
            None,
        );
        assert!(url.is_ok());
    }

    #[test]
    fn caps_give_both_ends_of_a_range() {
        // 333333 is 30 fps and 2000000 is 5 fps.
        let modes = modes_from_caps(1280, 720, 333_333, 2_000_000);
        assert_eq!(modes.len(), 2);
        assert!((modes[0].fps - 30.0).abs() < 0.01);
        assert!((modes[1].fps - 5.0).abs() < 0.01);
        assert_eq!((modes[0].width, modes[0].height), (1280, 720));
    }

    #[test]
    fn caps_with_unset_interval_keep_the_other_end() {
        let modes = modes_from_caps(640, 480, 333_333, 0);
        assert_eq!(modes.len(), 1);
        assert!(modes_from_caps(640, 480, 0, -1).is_empty());
    }

    #[test]
    fn caps_with_bad_size_give_nothing() {
        assert!(modes_from_caps(0, 480, 333_333, 333_333).is_empty());
        assert!(modes_from_caps(-1, 480, 333_333, 333_333).is_empty());
        assert!(modes_from_caps(640, 0, 333_333, 333_333).is_empty());
    }

    #[test]
    fn windows_modes_optional() {
        let cam = camera("Cam".into(), "@device_pnp_x".into(), None);
        assert_eq!(cam.name, "Cam");
        assert_eq!(cam.unique_id, "@device_pnp_x");
        assert!(cam.modes.is_empty());
    }

    #[test]
    fn camera_modes_are_sorted_and_deduplicated() {
        let mut modes = modes_from_caps(640, 480, 333_333, 333_333);
        modes.extend(modes_from_caps(1280, 720, 333_333, 333_333));
        let cam = camera("Cam".into(), "x".into(), Some(modes));
        assert_eq!(cam.modes.len(), 2);
        assert_eq!(cam.modes[0].width, 1280);
    }

    #[cfg(windows)]
    #[test]
    fn windows_list_does_not_panic_without_devices() {
        let start = std::time::Instant::now();
        let _ = crate::list_devices().expect("list returns");
        assert!(
            start.elapsed() < std::time::Duration::from_secs(1),
            "took {:?}",
            start.elapsed()
        );
    }
}
