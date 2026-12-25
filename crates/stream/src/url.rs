use crate::secret::Passphrase;
use std::fmt;

/// The SRT default receive latency, in ms (libsrt `SRTO_RCVLATENCY`).
pub const DEFAULT_SRT_LATENCY_MS: u32 = 120;
/// SRT accepts more, but a minute of delay is no longer a check of a live signal.
pub const MAX_SRT_LATENCY_MS: u32 = 60_000;

/// How many URLs OPEN STREAM remembers.
const RECENT: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Srt,
    Rtsp,
    Rtmp,
    Rtmps,
}

impl Protocol {
    pub fn scheme(self) -> &'static str {
        match self {
            Protocol::Srt => "srt",
            Protocol::Rtsp => "rtsp",
            Protocol::Rtmp => "rtmp",
            Protocol::Rtmps => "rtmps",
        }
    }

    fn default_port(self) -> Option<u16> {
        match self {
            Protocol::Srt => None,
            Protocol::Rtsp => Some(554),
            Protocol::Rtmp => Some(1935),
            Protocol::Rtmps => Some(443),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SrtMode {
    /// AnyPlay connects to the sender.
    Caller,
    /// AnyPlay waits for the sender to connect.
    Listener,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RtspTransport {
    Udp,
    /// The default: it passes NAT and firewalls, and loses no packet on a busy network.
    Tcp,
}

/// Why a URL cannot open. The panel shows its own label for each; `Display` is for the log, and
/// never repeats a value from the URL, so a passphrase cannot leak through an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamError {
    Empty,
    NoProtocol,
    /// The scheme, lower case.
    Protocol(String),
    NoHost,
    NoPort,
    BadPort,
    NoPath,
    BadPassphrase,
    /// A query key given twice.
    Repeated(String),
    /// A query key whose value AnyPlay cannot use.
    BadValue {
        key: String,
    },
}

impl fmt::Display for StreamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StreamError::Empty => f.write_str("no URL"),
            StreamError::NoProtocol => {
                f.write_str("the URL has no protocol (srt://, rtsp://, rtmp://)")
            }
            StreamError::Protocol(p) => write!(f, "protocol {p} is not supported"),
            StreamError::NoHost => f.write_str("the URL has no host"),
            StreamError::NoPort => f.write_str("the URL has no port"),
            StreamError::BadPort => f.write_str("the port is not 1 to 65535"),
            StreamError::NoPath => f.write_str("the URL has no application name"),
            StreamError::BadPassphrase => f.write_str("the passphrase is not 10 to 79 characters"),
            StreamError::Repeated(k) => write!(f, "{k} is given more than once"),
            StreamError::BadValue { key } => write!(f, "the value of {key} is not valid"),
        }
    }
}

impl std::error::Error for StreamError {}

/// One stream as the operator gave it. `Debug` masks the passphrase.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamSpec {
    pub protocol: Protocol,
    /// `0.0.0.0` for a listener with no address.
    pub host: String,
    pub port: u16,
    /// RTSP and RTMP: the path from the first `/`, without the query.
    pub path: String,
    /// RTSP and RTMP: `user` or `user:password`. Never shown or saved with the password.
    pub userinfo: Option<String>,
    /// Query parts that AnyPlay does not read, passed on to FFmpeg as typed, because a server
    /// can check the exact text.
    pub extra_query: Vec<String>,
    pub srt_mode: SrtMode,
    pub srt_latency_ms: u32,
    pub srt_stream_id: Option<String>,
    pub srt_passphrase: Option<Passphrase>,
    pub rtsp_transport: RtspTransport,
    /// RTMP: wait for one publisher.
    pub listen: bool,
}

impl StreamSpec {
    pub fn parse(url: &str) -> Result<StreamSpec, StreamError> {
        let url = url.trim();
        if url.is_empty() {
            return Err(StreamError::Empty);
        }
        let Some((scheme, rest)) = url.split_once("://") else {
            return Err(StreamError::NoProtocol);
        };
        let scheme = scheme.to_ascii_lowercase();
        let protocol = match scheme.as_str() {
            "srt" => Protocol::Srt,
            "rtsp" => Protocol::Rtsp,
            "rtmp" => Protocol::Rtmp,
            "rtmps" => Protocol::Rtmps,
            _ => return Err(StreamError::Protocol(scheme)),
        };
        let (before_query, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (authority, path) = match before_query.find('/') {
            Some(i) => (&before_query[..i], &before_query[i..]),
            None => (before_query, ""),
        };
        let (userinfo, hostport) = match authority.rsplit_once('@') {
            Some((u, h)) => (Some(u.to_owned()), h),
            None => (None, authority),
        };
        let (host, port) = split_host_port(hostport)?;
        let (pairs, extra_query) = split_query(protocol, query)?;

        let mut spec = StreamSpec {
            protocol,
            host,
            port: 0,
            path: path.to_owned(),
            userinfo: userinfo.filter(|u| !u.is_empty()),
            extra_query,
            srt_mode: SrtMode::Caller,
            srt_latency_ms: DEFAULT_SRT_LATENCY_MS,
            srt_stream_id: None,
            srt_passphrase: None,
            rtsp_transport: RtspTransport::Tcp,
            listen: false,
        };
        spec.port = match (port, protocol.default_port()) {
            (Some(p), _) | (None, Some(p)) => p,
            (None, None) => return Err(StreamError::NoPort),
        };
        match protocol {
            Protocol::Srt => spec.read_srt(pairs)?,
            Protocol::Rtsp => spec.read_rtsp(pairs)?,
            Protocol::Rtmp | Protocol::Rtmps => spec.read_rtmp(pairs)?,
        }
        Ok(spec)
    }

    fn read_srt(&mut self, pairs: Vec<(String, String)>) -> Result<(), StreamError> {
        if self.host.is_empty() {
            self.host = "0.0.0.0".into();
        }
        let wildcard = self.is_wildcard();
        self.srt_mode = if wildcard {
            SrtMode::Listener
        } else {
            SrtMode::Caller
        };
        for (k, v) in pairs {
            match k.as_str() {
                "mode" => {
                    self.srt_mode = match v.to_ascii_lowercase().as_str() {
                        "caller" | "client" if !wildcard => SrtMode::Caller,
                        "listener" | "server" => SrtMode::Listener,
                        _ => return Err(bad("mode")),
                    }
                }
                "latency" => {
                    self.srt_latency_ms = v
                        .parse()
                        .ok()
                        .filter(|ms| *ms <= MAX_SRT_LATENCY_MS)
                        .ok_or_else(|| bad("latency"))?
                }
                "streamid" | "stream_id" => self.srt_stream_id = Some(v).filter(|s| !s.is_empty()),
                "passphrase" => {
                    self.srt_passphrase =
                        Some(Passphrase::new(v).ok_or(StreamError::BadPassphrase)?)
                }
                // pbkeylen: libsrt picks the key length from the sender.
                _ => {}
            }
        }
        Ok(())
    }

    fn read_rtsp(&mut self, pairs: Vec<(String, String)>) -> Result<(), StreamError> {
        if self.host.is_empty() {
            return Err(StreamError::NoHost);
        }
        for (k, v) in pairs {
            if k == "rtsp_transport" {
                self.rtsp_transport = match v.to_ascii_lowercase().as_str() {
                    "udp" => RtspTransport::Udp,
                    "tcp" => RtspTransport::Tcp,
                    _ => return Err(bad("rtsp_transport")),
                }
            }
        }
        Ok(())
    }

    fn read_rtmp(&mut self, pairs: Vec<(String, String)>) -> Result<(), StreamError> {
        if self.host.is_empty() {
            return Err(StreamError::NoHost);
        }
        if self.path.trim_matches('/').is_empty() {
            return Err(StreamError::NoPath);
        }
        self.listen = self.host == "0.0.0.0";
        for (k, v) in pairs {
            if k == "listen" {
                self.listen = match v.as_str() {
                    "1" | "true" | "yes" => true,
                    "0" | "false" | "no" => false,
                    _ => return Err(bad("listen")),
                }
            }
        }
        // FFmpeg's RTMP server has no TLS.
        if self.listen && self.protocol == Protocol::Rtmps {
            return Err(bad("listen"));
        }
        Ok(())
    }

    fn base(&self, with_password: bool) -> String {
        let user = self.userinfo.as_deref().map(|u| {
            if with_password {
                u.to_owned()
            } else {
                u.split(':').next().unwrap_or_default().to_owned()
            }
        });
        let user = user.map(|u| format!("{u}@")).unwrap_or_default();
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        format!(
            "{}://{user}{host}:{}{}",
            self.protocol.scheme(),
            self.port,
            self.path
        )
    }

    /// The URL that FFmpeg opens for RTSP and RTMP: the query keys that AnyPlay reads are taken
    /// out and become options. SRT never goes to FFmpeg as a URL, so its form has no secret.
    pub fn player_url(&self) -> String {
        let with_password = self.protocol != Protocol::Srt;
        join(self.base(with_password), &self.extra_query)
    }

    /// The URL with no secret and with AnyPlay's own keys: the one the panel, the FILE tab and
    /// the recent list show. Parsed again, it opens the same stream (less the secrets).
    pub fn display_url(&self) -> String {
        let mut q: Vec<(String, String)> = Vec::new();
        match self.protocol {
            Protocol::Srt => {
                if self.srt_mode == SrtMode::Listener && !self.is_wildcard() {
                    q.push(("mode".into(), "listener".into()));
                }
                if self.srt_latency_ms != DEFAULT_SRT_LATENCY_MS {
                    q.push(("latency".into(), self.srt_latency_ms.to_string()));
                }
                if let Some(id) = &self.srt_stream_id {
                    q.push(("streamid".into(), id.clone()));
                }
            }
            Protocol::Rtsp => {
                if self.rtsp_transport == RtspTransport::Udp {
                    q.push(("rtsp_transport".into(), "udp".into()));
                }
            }
            Protocol::Rtmp | Protocol::Rtmps => {
                if self.listen && self.host != "0.0.0.0" {
                    q.push(("listen".into(), "1".into()));
                }
            }
        }
        let own = q.iter().map(|(k, v)| format!("{k}={}", encode(v)));
        let parts: Vec<String> = own.chain(self.extra_query.iter().cloned()).collect();
        join(self.base(false), &parts)
    }

    /// The form that the settings file keeps: no passphrase, no password.
    pub fn recent_url(&self) -> String {
        self.display_url()
    }

    /// Where the stream comes from, as the FILE tab shows it.
    pub fn address(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    /// The host means "every interface" (`0.0.0.0` or `::`), so nobody can call it.
    pub fn is_wildcard(&self) -> bool {
        self.host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|a| a.is_unspecified())
    }

    /// AnyPlay waits for the sender to connect.
    pub fn is_listener(&self) -> bool {
        match self.protocol {
            Protocol::Srt => self.srt_mode == SrtMode::Listener,
            Protocol::Rtmp | Protocol::Rtmps => self.listen,
            Protocol::Rtsp => false,
        }
    }
}

fn bad(key: &str) -> StreamError {
    StreamError::BadValue { key: key.into() }
}

fn split_host_port(hp: &str) -> Result<(String, Option<u16>), StreamError> {
    let (host, port) = if let Some(rest) = hp.strip_prefix('[') {
        let (h, after) = rest.split_once(']').ok_or(StreamError::NoHost)?;
        (h, after.strip_prefix(':'))
    } else {
        match hp.rsplit_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (hp, None),
        }
    };
    let port = match port {
        None => None,
        Some(p) => Some(
            p.parse::<u16>()
                .ok()
                .filter(|p| *p != 0)
                .ok_or(StreamError::BadPort)?,
        ),
    };
    Ok((host.to_ascii_lowercase(), port))
}

/// The query keys that AnyPlay reads itself. Every other part belongs to the server.
fn own_keys(protocol: Protocol) -> &'static [&'static str] {
    match protocol {
        Protocol::Srt => &[
            "mode",
            "latency",
            "streamid",
            "stream_id",
            "passphrase",
            "pbkeylen",
        ],
        Protocol::Rtsp => &["rtsp_transport"],
        Protocol::Rtmp | Protocol::Rtmps => &["listen"],
    }
}

/// AnyPlay's own keys, decoded and in lower case, and the other parts as typed.
type SplitQuery = (Vec<(String, String)>, Vec<String>);

fn split_query(protocol: Protocol, query: &str) -> Result<SplitQuery, StreamError> {
    let mut own: Vec<(String, String)> = Vec::new();
    let mut extra = Vec::new();
    for part in query.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = part.split_once('=').unwrap_or((part, ""));
        let k = decode(k).to_ascii_lowercase();
        if !own_keys(protocol).contains(&k.as_str()) {
            extra.push(escape_unsafe(part));
        } else if own.iter().any(|(seen, _)| *seen == k) {
            return Err(StreamError::Repeated(k));
        } else {
            own.push((k, decode(v)));
        }
    }
    Ok((own, extra))
}

/// Keeps the text as typed, apart from bytes that no URL can hold: spaces, control characters
/// and everything outside ASCII.
fn escape_unsafe(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_graphic() {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Percent-decoding. A `%` that is not followed by two hex digits stays as it is.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'.'
            | b'_'
            | b'~'
            | b'/'
            | b':'
            | b'!'
            | b','
            | b'=' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn join(base: String, query: &[String]) -> String {
    if query.is_empty() {
        base
    } else {
        format!("{base}?{}", query.join("&"))
    }
}

/// OPEN STREAM's list: newest first, no repeats, at most ten, never a secret.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentUrls(Vec<String>);

impl RecentUrls {
    /// From the settings file. An entry that does not parse is dropped, and one that holds a
    /// secret (from an older or hand-edited file) loses it.
    pub fn from_saved(saved: Vec<String>) -> Self {
        let mut list = RecentUrls::default();
        for url in saved.iter().rev() {
            if let Ok(spec) = StreamSpec::parse(url) {
                list.push(&spec);
            }
        }
        list
    }

    pub fn push(&mut self, spec: &StreamSpec) {
        let url = spec.recent_url();
        self.0.retain(|u| *u != url);
        self.0.insert(0, url);
        self.0.truncate(RECENT);
    }

    pub fn urls(&self) -> &[String] {
        &self.0
    }
}
