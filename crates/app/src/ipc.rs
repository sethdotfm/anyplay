//! A small local registry of running AnyPlay windows (ADR 0007). Each window registers an
//! endpoint, a socket in a private per-user folder on macOS and a named pipe on Windows. Cmd+Q
//! sends QUIT to every other endpoint, then closes its own window.
//!
//! The windows share nothing else: no state, no files, no lock. A message that is not QUIT
//! does nothing.

use std::io;

#[cfg(unix)]
mod sys {
    use std::io::{self, BufRead, BufReader, Read, Write};
    use std::os::unix::fs::DirBuilderExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::JoinHandle;

    pub struct Endpoint {
        path: PathBuf,
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    /// The folder of one registry. `$TMPDIR` is already private to the user on macOS; the
    /// folder is 0700 on any Unix.
    pub fn folder(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("anyplay-ipc-{name}"))
    }

    pub fn user_name() -> String {
        std::env::var("USER").unwrap_or_else(|_| "user".into())
    }

    fn ensure(dir: &Path) -> io::Result<()> {
        match std::fs::DirBuilder::new().mode(0o700).create(dir) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => Err(e),
            _ => Ok(()),
        }
    }

    pub fn path_of(name: &str, id: &str) -> PathBuf {
        folder(name).join(format!("{id}.sock"))
    }

    pub fn bind(
        name: &str,
        id: &str,
        on_message: impl Fn(&str) + Send + 'static,
    ) -> io::Result<Endpoint> {
        let dir = folder(name);
        ensure(&dir)?;
        let path = path_of(name, id);
        // A file with this name is from a window that died.
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::Builder::new()
            .name("anyplay-ipc".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    if flag.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    let mut line = String::new();
                    // A peer that connects and says nothing must not hold the loop.
                    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(1)));
                    // One short line is the whole protocol, so a long one is noise.
                    let mut reader = BufReader::new(stream).take(256);
                    if reader.read_line(&mut line).is_ok_and(|n| n > 0) {
                        on_message(line.trim());
                    }
                }
            })?;
        Ok(Endpoint {
            path,
            stop,
            thread: Some(thread),
        })
    }

    impl Drop for Endpoint {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            // Wakes the accept call. With the socket file gone (macOS cleans its temporary folder)
            // nothing can wake it, and a join would hold the close: the thread ends with the process.
            let woken = UnixStream::connect(&self.path).is_ok();
            if let Some(t) = self.thread.take()
                && woken
            {
                let _ = t.join();
            }
            let _ = std::fs::remove_file(&self.path);
        }
    }

    /// The ids in the registry. A file that nothing answers on is stale and is removed.
    pub fn list(name: &str) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(folder(name)) else {
            return Vec::new();
        };
        let mut ids = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(id) = path
                .extension()
                .is_some_and(|e| e == "sock")
                .then(|| path.file_stem().and_then(|s| s.to_str()))
                .flatten()
            else {
                continue;
            };
            match UnixStream::connect(&path) {
                Ok(_) => ids.push(id.to_owned()),
                Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => {
                    let _ = std::fs::remove_file(&path);
                }
                Err(_) => {}
            }
        }
        ids.sort();
        ids
    }

    pub fn send(name: &str, id: &str, message: &str) -> io::Result<()> {
        let mut stream = UnixStream::connect(path_of(name, id))?;
        stream.set_write_timeout(Some(std::time::Duration::from_secs(1)))?;
        stream.write_all(message.as_bytes())
    }
}

#[cfg(windows)]
mod sys {
    use std::io::{self, Write};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::JoinHandle;
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_NO_DATA, ERROR_PIPE_CONNECTED, GetLastError, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{PIPE_ACCESS_INBOUND, ReadFile};
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_TYPE_BYTE, PIPE_WAIT,
    };

    pub struct Endpoint {
        name: String,
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    pub fn user_name() -> String {
        std::env::var("USERNAME").unwrap_or_else(|_| "user".into())
    }

    fn prefix(name: &str) -> String {
        format!("anyplay-ipc-{name}-")
    }

    fn pipe_path(name: &str, id: &str) -> String {
        format!(r"\\.\pipe\{}{id}", prefix(name))
    }

    /// A handle of the pipe, as an integer so that it can cross to the thread.
    struct Pipe(isize);

    // SAFETY: a pipe handle is usable from any thread.
    unsafe impl Send for Pipe {}

    fn create(path: &str) -> io::Result<Pipe> {
        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        // SAFETY: `wide` is NUL-terminated and outlives the call; no security attributes means
        // the default, which lets other users read the pipe but not write to it.
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                512,
                512,
                0,
                std::ptr::null(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Pipe(handle as isize))
    }

    /// Waits for one client, reads its line and closes the pipe.
    fn serve_one(pipe: Pipe) -> Option<String> {
        let handle = pipe.0 as *mut std::ffi::c_void;
        // SAFETY: `handle` is the open pipe made by `create`; it is closed once, below.
        unsafe {
            // A client that wrote and closed before this call leaves ERROR_NO_DATA, and its bytes
            // are still in the pipe: read them in all three cases.
            let connected = ConnectNamedPipe(handle, std::ptr::null_mut()) != 0 || {
                let e = GetLastError();
                e == ERROR_PIPE_CONNECTED || e == ERROR_NO_DATA
            };
            let mut text = None;
            if connected {
                let mut buf = [0u8; 256];
                let mut read = 0u32;
                // The result is not checked: a closed client ends the read with an error, after
                // the bytes it wrote.
                ReadFile(
                    handle,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut read,
                    std::ptr::null_mut(),
                );
                if read > 0 {
                    text = Some(String::from_utf8_lossy(&buf[..read as usize]).into_owned());
                }
                DisconnectNamedPipe(handle);
            }
            CloseHandle(handle);
            text
        }
    }

    pub fn bind(
        name: &str,
        id: &str,
        on_message: impl Fn(&str) + Send + 'static,
    ) -> io::Result<Endpoint> {
        let path = pipe_path(name, id);
        // Made here, so the pipe is in the list when `bind` returns.
        let mut pipe = create(&path)?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let again = path.clone();
        let thread = std::thread::Builder::new()
            .name("anyplay-ipc".into())
            .spawn(move || {
                loop {
                    let message = serve_one(pipe);
                    if flag.load(Ordering::SeqCst) {
                        break;
                    }
                    // The next pipe is made before the message runs, to keep the gap short.
                    match create(&again) {
                        Ok(next) => pipe = next,
                        Err(_) => break,
                    }
                    if let Some(m) = message {
                        on_message(m.lines().next().unwrap_or("").trim());
                    }
                }
            })?;
        Ok(Endpoint {
            name: path,
            stop,
            thread: Some(thread),
        })
    }

    impl Drop for Endpoint {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            // Wakes the wait for a client.
            if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(&self.name) {
                let _ = f.write_all(b"\n");
            }
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    pub fn list(name: &str) -> Vec<String> {
        let want = prefix(name);
        let Ok(entries) = std::fs::read_dir(r"\\.\pipe\") else {
            return Vec::new();
        };
        let mut ids: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                e.file_name()
                    .to_str()
                    .and_then(|n| n.strip_prefix(&want))
                    .map(str::to_owned)
            })
            .collect();
        ids.sort();
        ids
    }

    pub fn send(name: &str, id: &str, message: &str) -> io::Result<()> {
        // The server makes a new pipe right after each client, so a first try can land in the gap.
        let path = pipe_path(name, id);
        let mut last = io::Error::from(io::ErrorKind::NotFound);
        for _ in 0..5 {
            match std::fs::OpenOptions::new().write(true).open(&path) {
                Ok(mut f) => return f.write_all(message.as_bytes()),
                Err(e) => last = e,
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err(last)
    }
}

/// The registry that all windows of one user share. `Registry::user()` is the real one; tests
/// use `named` so they never reach a window that the operator has open.
#[derive(Clone, Debug)]
pub struct Registry {
    name: String,
}

/// An instance in the registry. Dropping it removes the endpoint.
pub struct Instance {
    _endpoint: sys::Endpoint,
}

impl Registry {
    /// The registry of this user. `ANYPLAY_IPC_NAME` replaces the name, for tests that start
    /// real windows.
    pub fn user() -> Self {
        let name = std::env::var("ANYPLAY_IPC_NAME")
            .ok()
            .filter(|n| !n.is_empty())
            .unwrap_or_else(sys::user_name);
        Self::named(&name)
    }

    pub fn named(name: &str) -> Self {
        // Only a short, plain name: it is part of a file or pipe name.
        let name: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        Self { name }
    }

    /// An id for this process: its process number.
    pub fn own_id() -> String {
        std::process::id().to_string()
    }

    /// Adds an endpoint called `id`. `on_quit` runs on another thread for each QUIT message.
    pub fn register(&self, id: &str, on_quit: impl Fn() + Send + 'static) -> io::Result<Instance> {
        let endpoint = sys::bind(&self.name, id, move |message| {
            if message == "QUIT" {
                on_quit();
            }
        })?;
        Ok(Instance {
            _endpoint: endpoint,
        })
    }

    /// The ids of the windows that answer, in order.
    pub fn instances(&self) -> Vec<String> {
        sys::list(&self.name)
    }

    /// Sends QUIT to every instance except `own_id`. Returns how many it reached.
    pub fn quit_others(&self, own_id: &str) -> usize {
        self.instances()
            .iter()
            .filter(|id| id.as_str() != own_id)
            .filter(|id| self.send(id, "QUIT\n").is_ok())
            .count()
    }

    pub fn send(&self, id: &str, message: &str) -> io::Result<()> {
        sys::send(&self.name, id, message)
    }

    /// Where the endpoint of `id` is, for the test of a stale file.
    #[cfg(unix)]
    pub fn path_of(&self, id: &str) -> std::path::PathBuf {
        sys::path_of(&self.name, id)
    }
}
