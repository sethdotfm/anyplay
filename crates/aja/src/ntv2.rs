//! The real card layer: the C functions of `shim/anyplay_aja.h`, built with libajantv2 into the
//! `anyplay_aja` library, which loads at run time from the program's folder.

use crate::{CardInfo, CardLayer, Listing, ModeInfo, Rp188};
use libloading::Library;
use std::ffi::{CStr, CString, c_char};
use std::path::PathBuf;
use std::sync::OnceLock;

/// Matches `AP_AJA_ABI` in the header.
const ABI: u32 = 1;

#[repr(C)]
struct CardC {
    serial: [c_char; 64],
    name: [c_char; 128],
    inputs: u32,
    audio_channels: u32,
    mode_count: u32,
}

#[repr(C)]
struct ModeC {
    id: [c_char; 64],
    width: u32,
    height: u32,
    fps_num: u32,
    fps_den: u32,
    interlaced: u32,
}

struct Api {
    card_count: unsafe extern "C" fn() -> u32,
    card: unsafe extern "C" fn(u32, *mut CardC) -> i32,
    mode: unsafe extern "C" fn(u32, u32, *mut ModeC) -> i32,
    rp188: unsafe extern "C" fn(*const c_char, u32, *mut u32) -> i32,
    /// Keeps the functions above valid. Never unloaded: the library holds no open card.
    _lib: Library,
}

fn file_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "libanyplay_aja.dylib"
    } else if cfg!(windows) {
        "anyplay_aja.dll"
    } else {
        "libanyplay_aja.so"
    }
}

/// The program's folder, the bundle's Frameworks (macOS), then the deps folder of a dev build.
fn candidates() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
    {
        dirs.push(exe_dir.join("../Frameworks"));
        dirs.push(exe_dir);
    }
    dirs.push(PathBuf::from(env!("ANYPLAY_AJA_DEV_DIR")));
    dirs.into_iter().map(|d| d.join(file_name())).collect()
}

fn load(path: &PathBuf) -> Option<Api> {
    if !path.is_file() {
        return None;
    }
    // SAFETY: the file is the `anyplay_aja` library of the deps build; each symbol has the
    // signature of `anyplay_aja.h`, and the ABI number is checked before any other call.
    unsafe {
        let lib = Library::new(path).ok()?;
        let abi: unsafe extern "C" fn() -> u32 = *lib.get(b"ap_aja_abi\0").ok()?;
        if abi() != ABI {
            return None;
        }
        Some(Api {
            card_count: *lib.get(b"ap_aja_card_count\0").ok()?,
            card: *lib.get(b"ap_aja_card\0").ok()?,
            mode: *lib.get(b"ap_aja_mode\0").ok()?,
            rp188: *lib.get(b"ap_aja_rp188\0").ok()?,
            _lib: lib,
        })
    }
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| candidates().iter().find_map(load))
        .as_ref()
}

fn text(field: &[c_char]) -> String {
    // The shim always ends the field with a NUL; a damaged one reads as empty.
    let bytes: Vec<u8> = field.iter().map(|&c| c as u8).collect();
    CStr::from_bytes_until_nul(&bytes)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub struct Ntv2 {
    api: &'static Api,
}

impl Ntv2 {
    pub fn load() -> Option<Self> {
        api().map(|api| Self { api })
    }

    fn card(&self, index: u32) -> Option<CardInfo> {
        // SAFETY: the shim fills a zeroed struct of the layout of `ap_aja_card_info`.
        let mut c: CardC = unsafe { std::mem::zeroed() };
        if unsafe { (self.api.card)(index, &mut c) } != 1 {
            return None;
        }
        let modes = (0..c.mode_count)
            .filter_map(|m| {
                // SAFETY: as above, for `ap_aja_mode_info`.
                let mut mc: ModeC = unsafe { std::mem::zeroed() };
                (unsafe { (self.api.mode)(index, m, &mut mc) } == 1).then(|| ModeInfo {
                    id: text(&mc.id),
                    width: mc.width,
                    height: mc.height,
                    fps_num: mc.fps_num,
                    fps_den: mc.fps_den,
                    interlaced: mc.interlaced != 0,
                })
            })
            .collect();
        Some(CardInfo {
            serial: text(&c.serial),
            name: text(&c.name),
            inputs: c.inputs,
            modes,
            audio_channels: c.audio_channels,
        })
    }
}

impl CardLayer for Ntv2 {
    fn list(&self) -> Listing {
        // SAFETY: no arguments; the shim only asks the driver.
        let count = unsafe { (self.api.card_count)() };
        if count == 0 {
            return Listing::NoDriver;
        }
        Listing::Cards((0..count).filter_map(|i| self.card(i)).collect())
    }

    fn rp188(&self, serial: &str, input: u32) -> Option<Rp188> {
        let serial = CString::new(serial).ok()?;
        let mut words = [0u32; 3];
        // SAFETY: a NUL-ended string and room for the three words the shim writes.
        let read = unsafe { (self.api.rp188)(serial.as_ptr(), input, words.as_mut_ptr()) };
        (read == 1).then_some(Rp188 {
            dbb: words[0],
            lo: words[1],
            hi: words[2],
        })
    }
}
