//! A photo for mpv: the develop runs on a thread, and mpv reads the picture as one 16-bit PPM
//! through a stream callback, so no file is written. The PPM opens with FFmpeg's ppm_pipe image
//! demuxer, so the still rules of the image demuxer apply. The color tags go on `vf=format`.

use crate::core::{Core, Error};
use crate::stream_cb::{self, ByteSource, Registration};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread::JoinHandle;

pub const PROTOCOL: &str = "anyplay-photo";

#[derive(Default)]
struct State {
    data: Option<Result<Vec<u8>, String>>,
    pos: usize,
    cancelled: bool,
}

/// The picture bytes. A read waits for the develop.
#[derive(Default)]
struct Bytes {
    state: Mutex<State>,
    ready: Condvar,
}

impl Bytes {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn put(&self, r: Result<Vec<u8>, String>) {
        self.lock().data = Some(r);
        self.ready.notify_all();
    }
}

impl ByteSource for Bytes {
    fn read(&self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut s = self.lock();
        while s.data.is_none() && !s.cancelled {
            s = self.ready.wait(s).unwrap_or_else(|e| e.into_inner());
        }
        if s.cancelled {
            return Ok(0);
        }
        let pos = s.pos;
        match s.data.as_ref() {
            Some(Ok(d)) => {
                let n = buf.len().min(d.len() - pos);
                buf[..n].copy_from_slice(&d[pos..pos + n]);
                s.pos += n;
                Ok(n)
            }
            Some(Err(e)) => Err(std::io::Error::other(e.clone())),
            None => Ok(0),
        }
    }

    fn cancel(&self) {
        self.lock().cancelled = true;
        self.ready.notify_all();
    }
}

/// An open photo. Dropping it stops mpv's read and waits for the develop to end.
pub struct PhotoLoad {
    _registration: Registration,
    bytes: Arc<Bytes>,
    thread: Option<JoinHandle<()>>,
}

impl PhotoLoad {
    /// Starts the develop of `path` and loads it into `core`. One photo for each core.
    pub fn start(core: &Arc<Core>, path: &Path) -> Result<PhotoLoad, Error> {
        stream_cb::install(core, PROTOCOL)?;
        core.set_property("demuxer-lavf-format", "ppm_pipe")?;
        let bytes = Arc::new(Bytes::default());
        let registration = Registration::new(PROTOCOL, bytes.clone());
        let (b, weak, file) = (bytes.clone(), Arc::downgrade(core), path.to_path_buf());
        let thread = std::thread::Builder::new()
            .name("anyplay-photo-develop".into())
            .spawn(move || develop(&b, &weak, &file))
            .map_err(|_| Error::Unavailable)?;
        let load = PhotoLoad {
            _registration: registration,
            bytes,
            thread: Some(thread),
        };
        core.load_url(&load._registration.url())?;
        Ok(load)
    }

    /// The reason when the develop failed.
    pub fn error(&self) -> Option<String> {
        match self.bytes.lock().data.as_ref() {
            Some(Err(e)) => Some(e.clone()),
            _ => None,
        }
    }
}

fn develop(bytes: &Bytes, core: &Weak<Core>, path: &Path) {
    let r = anyplay_photo::develop(path).map_err(|e| e.to_string());
    if let (Ok(p), Some(core)) = (&r, core.upgrade()) {
        let vf = format!(
            "format=primaries={}:gamma={}",
            p.color.primaries, p.color.transfer
        );
        // Before the bytes: the filter is in place for the first frame. `pre` puts it before a LUT
        // and keeps the LUT. The core is let go here, so the release thread is the last to hold it.
        let _ = core.command(&["vf", "pre", &vf]);
    }
    bytes.put(r.map(|p| p.to_ppm()));
}

impl Drop for PhotoLoad {
    fn drop(&mut self) {
        self.bytes.cancel();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photo_bytes_wait_for_the_develop_and_stop_on_cancel() {
        let b = Arc::new(Bytes::default());
        let b2 = b.clone();
        let t = std::thread::spawn(move || {
            let mut buf = [0u8; 4];
            let n = b2.read(&mut buf).unwrap();
            (n, buf)
        });
        std::thread::sleep(std::time::Duration::from_millis(20));
        b.put(Ok(b"P6\n1".to_vec()));
        assert_eq!(t.join().unwrap(), (4, *b"P6\n1"));
        let mut buf = [0u8; 4];
        assert_eq!(b.read(&mut buf).unwrap(), 0, "the end");
        let c = Arc::new(Bytes::default());
        let c2 = c.clone();
        let t = std::thread::spawn(move || c2.read(&mut [0u8; 4]).unwrap());
        c.cancel();
        assert_eq!(t.join().unwrap(), 0);
        let e = Bytes::default();
        e.put(Err("LibRaw cannot read the file".into()));
        assert!(e.read(&mut [0u8; 4]).is_err());
    }
}
