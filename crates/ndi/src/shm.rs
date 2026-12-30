//! The shared memory of protocol 1.1: the helper writes slots, AnyPlay reads them. The layout
//! and the steps of a read are in docs/PROTOCOL.md of the helper's repository. Every number
//! that the other process wrote is checked against the mapped size before it is used.
#![allow(unsafe_code)]

use crate::protocol::{SHM_HEADER_LEN, Shm, ShmHeader};
use std::io;
use std::sync::atomic::{AtomicU64, Ordering, fence};

const WRITTEN: usize = 24;
const READ: usize = 32;
const DROPPED: usize = 40;
const RECORDS: usize = 48;
const RECORD_BYTES: usize = 56;
/// The fields that AnyPlay uses: number, timecode, samples, flags.
const RECORD_USED: u64 = 24;

pub const FLAG_INTERLACED: u32 = 1;
pub const FLAG_ALPHA: u32 = 2;
/// The signal or the audio broke before this slot.
pub const FLAG_GAP: u32 = 4;

/// One mapped area.
struct Mapping {
    ptr: *mut u8,
    len: usize,
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
    /// The name of an area that this side made, to take away at the end.
    #[cfg(unix)]
    owned: Option<std::ffi::CString>,
}

// SAFETY: the pointer is a mapping of this process, valid on every thread until `drop`.
unsafe impl Send for Mapping {}

impl Mapping {
    #[cfg(unix)]
    fn new(name: &str, len: usize, create: bool) -> io::Result<Mapping> {
        let c = std::ffi::CString::new(name).map_err(io::Error::other)?;
        let flags = if create {
            libc::O_RDWR | libc::O_CREAT | libc::O_EXCL
        } else {
            libc::O_RDWR
        };
        // SAFETY: `c` is NUL terminated; the descriptor is closed below on every path.
        let fd = unsafe { libc::shm_open(c.as_ptr(), flags, 0o600 as libc::c_uint) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let result = (|| {
            if create {
                // SAFETY: `fd` is open.
                if unsafe { libc::ftruncate(fd, len as libc::off_t) } != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            // SAFETY: `fstat` fills the zeroed struct.
            let mut st: libc::stat = unsafe { std::mem::zeroed() };
            if unsafe { libc::fstat(fd, &mut st) } != 0 {
                return Err(io::Error::last_os_error());
            }
            if u64::try_from(st.st_size).unwrap_or(0) < len as u64 {
                return Err(io::Error::other("the shared memory is smaller than named"));
            }
            // SAFETY: a new mapping of `len` bytes of an object that is at least that long.
            let ptr = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    len,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    fd,
                    0,
                )
            };
            if ptr == libc::MAP_FAILED {
                return Err(io::Error::last_os_error());
            }
            Ok(Mapping {
                ptr: ptr.cast(),
                len,
                owned: create.then(|| c.clone()),
            })
        })();
        // SAFETY: the mapping outlives the descriptor.
        unsafe { libc::close(fd) };
        if result.is_err() && create {
            // SAFETY: `c` is NUL terminated.
            unsafe { libc::shm_unlink(c.as_ptr()) };
        }
        result
    }

    #[cfg(windows)]
    fn new(name: &str, len: usize, create: bool) -> io::Result<Mapping> {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_ALL_ACCESS, MapViewOfFile, OpenFileMappingW,
            PAGE_READWRITE,
        };
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: `wide` is NUL terminated; the handle is closed below or in `drop`.
        let handle = unsafe {
            if create {
                let size = len as u64;
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    std::ptr::null(),
                    PAGE_READWRITE,
                    (size >> 32) as u32,
                    size as u32,
                    wide.as_ptr(),
                )
            } else {
                OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, wide.as_ptr())
            }
        };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: fails when the object is shorter than `len`.
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, len) };
        if view.Value.is_null() {
            let e = io::Error::last_os_error();
            unsafe { CloseHandle(handle) };
            return Err(e);
        }
        Ok(Mapping {
            ptr: view.Value.cast(),
            len,
            handle,
        })
    }

    /// The caller keeps `at + 8` inside the mapping and `at` a multiple of 8.
    fn atomic(&self, at: usize) -> &AtomicU64 {
        assert!(at.is_multiple_of(8) && at + 8 <= self.len);
        // SAFETY: in range and aligned (a mapping starts on a page); both sides use it as atomic.
        unsafe { &*(self.ptr.add(at) as *const AtomicU64) }
    }

    fn copy_out(&self, at: usize, out: &mut [u8]) {
        assert!(at + out.len() <= self.len);
        // SAFETY: in range; the writer may change the bytes, which the slot number then shows.
        unsafe { std::ptr::copy_nonoverlapping(self.ptr.add(at), out.as_mut_ptr(), out.len()) };
    }

    fn copy_in(&mut self, at: usize, data: &[u8]) {
        assert!(at + data.len() <= self.len);
        // SAFETY: in range.
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), self.ptr.add(at), data.len()) };
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: the pointer and length of the mapping made in `new`.
        #[cfg(unix)]
        unsafe {
            libc::munmap(self.ptr.cast(), self.len);
            if let Some(name) = &self.owned {
                libc::shm_unlink(name.as_ptr());
            }
        }
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::System::Memory::{MEMORY_MAPPED_VIEW_ADDRESS, UnmapViewOfFile};
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.ptr.cast(),
            });
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

/// Takes the name of an area away, for a helper that did not do it. The memory goes with the
/// last mapping. Windows has nothing to take away: there an area goes with its last handle.
pub fn remove(name: &str) {
    #[cfg(unix)]
    if let Ok(name) = std::ffi::CString::new(name) {
        // SAFETY: `name` is NUL terminated. A name that is gone already is no matter.
        unsafe { libc::shm_unlink(name.as_ptr()) };
    }
    #[cfg(windows)]
    let _ = name;
}

/// Where the parts of an area are.
#[derive(Clone, Copy, Debug)]
struct Layout {
    slots: u64,
    picture: usize,
    audio: usize,
    channels: u32,
    records: usize,
    record_bytes: usize,
}

impl Layout {
    fn check(header: &ShmHeader, records: u64, record_bytes: u64, len: u64) -> io::Result<Layout> {
        let bad = || io::Error::other("the shared memory header does not fit the shared memory");
        let slots = u64::from(header.slots);
        let slot = u64::from(header.picture_bytes) + u64::from(header.audio_bytes);
        let data_end = slot
            .checked_mul(slots)
            .and_then(|n| n.checked_add(SHM_HEADER_LEN as u64))
            .ok_or_else(bad)?;
        let records_end = record_bytes
            .checked_mul(slots)
            .and_then(|n| n.checked_add(records))
            .ok_or_else(bad)?;
        if slots == 0
            || record_bytes < RECORD_USED
            || !record_bytes.is_multiple_of(8)
            || !records.is_multiple_of(8)
            || records < SHM_HEADER_LEN as u64
            || data_end > len
            || records_end > len
        {
            return Err(bad());
        }
        Ok(Layout {
            slots,
            picture: header.picture_bytes as usize,
            audio: header.audio_bytes as usize,
            channels: header.audio_channels,
            records: records as usize,
            record_bytes: record_bytes as usize,
        })
    }

    fn slot_at(&self, n: u64) -> usize {
        SHM_HEADER_LEN + (n % self.slots) as usize * (self.picture + self.audio)
    }

    fn record_at(&self, n: u64) -> usize {
        self.records + (n % self.slots) as usize * self.record_bytes
    }
}

/// What one slot held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slot {
    pub number: u64,
    /// NDI timecode in 100 ns ticks.
    pub timecode: i64,
    /// Audio samples, for each channel.
    pub samples: u32,
    pub flags: u32,
}

/// AnyPlay's side of one area.
pub struct Ring {
    map: Mapping,
    layout: Layout,
}

impl Ring {
    pub fn open(shm: &Shm) -> io::Result<Ring> {
        let len = usize::try_from(shm.size).map_err(io::Error::other)?;
        if len < SHM_HEADER_LEN {
            return Err(io::Error::other("the shared memory is too small"));
        }
        let map = Mapping::new(&shm.name, len, false)?;
        let mut head = [0u8; SHM_HEADER_LEN];
        map.copy_out(0, &mut head);
        let header = ShmHeader::from_bytes(&head).map_err(io::Error::other)?;
        let u64_at = |i: usize| u64::from_le_bytes(head[i..i + 8].try_into().unwrap_or_default());
        let u32_at = |i: usize| u32::from_le_bytes(head[i..i + 4].try_into().unwrap_or_default());
        let layout = Layout::check(
            &header,
            u64_at(RECORDS),
            u64::from(u32_at(RECORD_BYTES)),
            shm.size,
        )?;
        Ok(Ring { map, layout })
    }

    /// Bytes of one picture.
    pub fn picture_bytes(&self) -> usize {
        self.layout.picture
    }

    pub fn audio_channels(&self) -> u32 {
        self.layout.channels
    }

    /// Takes the next slot, or `None` when there is none. A slot that the helper wrote over
    /// during the copy is skipped. `picture` and `audio` are resized to what the slot holds.
    pub fn read(&mut self, picture: &mut Vec<u8>, audio: &mut Vec<u8>) -> Option<Slot> {
        let l = self.layout;
        loop {
            let written = self.map.atomic(WRITTEN).load(Ordering::Acquire);
            let mut n = self.map.atomic(READ).load(Ordering::Relaxed);
            if n >= written {
                return None;
            }
            if written - n > l.slots {
                n = written - 1;
            }
            let record = l.record_at(n);
            let mut slot = None;
            if self.map.atomic(record).load(Ordering::Acquire) == n + 1 {
                let mut fields = [0u8; 16];
                self.map.copy_out(record + 8, &mut fields);
                let timecode = i64::from_le_bytes(fields[..8].try_into().unwrap_or_default());
                let samples = u32::from_le_bytes(fields[8..12].try_into().unwrap_or_default());
                let flags = u32::from_le_bytes(fields[12..].try_into().unwrap_or_default());
                let audio_len = (samples as usize)
                    .saturating_mul(l.channels as usize * 4)
                    .min(l.audio);
                picture.resize(l.picture, 0);
                audio.resize(audio_len, 0);
                self.map.copy_out(l.slot_at(n), picture);
                self.map.copy_out(l.slot_at(n) + l.picture, audio);
                fence(Ordering::Acquire);
                if self.map.atomic(record).load(Ordering::Relaxed) == n + 1 {
                    let frame = (l.channels as usize * 4).max(1);
                    slot = Some(Slot {
                        number: n,
                        timecode,
                        samples: (audio_len / frame) as u32,
                        flags,
                    });
                }
            }
            self.map.atomic(READ).store(n + 1, Ordering::Release);
            if slot.is_some() {
                return slot;
            }
        }
    }

    /// Slots that the helper wrote over before AnyPlay took them.
    pub fn dropped(&self) -> u64 {
        self.map.atomic(DROPPED).load(Ordering::Relaxed)
    }
}

/// The helper's side, for the fake helper and the tests. It takes the name away when it drops.
#[doc(hidden)]
pub struct Writer {
    map: Mapping,
    layout: Layout,
}

#[doc(hidden)]
impl Writer {
    const RECORD: u64 = 64;

    pub fn create(
        name: &str,
        slots: u32,
        picture_bytes: u32,
        audio_bytes: u32,
        audio_channels: u32,
    ) -> io::Result<(Writer, Shm)> {
        let header = ShmHeader {
            slots,
            picture_bytes,
            audio_bytes,
            audio_channels,
            written: 0,
            read: 0,
            dropped: 0,
        };
        let records = (SHM_HEADER_LEN as u64
            + u64::from(slots) * (u64::from(picture_bytes) + u64::from(audio_bytes)))
        .next_multiple_of(64);
        let size = records + u64::from(slots) * Self::RECORD;
        let layout = Layout::check(&header, records, Self::RECORD, size)?;
        let mut map = Mapping::new(name, size as usize, true)?;
        map.copy_in(0, &header.to_bytes());
        map.copy_in(RECORDS, &records.to_le_bytes());
        map.copy_in(RECORD_BYTES, &(Self::RECORD as u32).to_le_bytes());
        let shm = Shm {
            name: name.to_owned(),
            size,
        };
        Ok((Writer { map, layout }, shm))
    }

    /// Writes the next slot. `picture` and `audio` are cut to the room.
    pub fn write(&mut self, picture: &[u8], audio: &[u8], timecode: i64, flags: u32) {
        let l = self.layout;
        let n = self.map.atomic(WRITTEN).load(Ordering::Relaxed);
        if n.saturating_sub(self.map.atomic(READ).load(Ordering::Acquire)) >= l.slots {
            self.map.atomic(DROPPED).fetch_add(1, Ordering::Relaxed);
        }
        let record = l.record_at(n);
        self.map.atomic(record).store(0, Ordering::Relaxed);
        fence(Ordering::Release);
        let audio = &audio[..audio.len().min(l.audio)];
        self.map
            .copy_in(l.slot_at(n), &picture[..picture.len().min(l.picture)]);
        self.map.copy_in(l.slot_at(n) + l.picture, audio);
        let samples = (audio.len() / (l.channels as usize * 4).max(1)) as u32;
        self.map.copy_in(record + 8, &timecode.to_le_bytes());
        self.map.copy_in(record + 16, &samples.to_le_bytes());
        self.map.copy_in(record + 20, &flags.to_le_bytes());
        self.map.atomic(record).store(n + 1, Ordering::Release);
        self.map.atomic(WRITTEN).store(n + 1, Ordering::Release);
    }
}
