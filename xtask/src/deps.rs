//! `cargo xtask deps`: put the pinned FFmpeg and libmpv into `target/deps/<platform>`.
//! Pins live in `deps/versions.toml`. The default downloads the prebuilt archive that the
//! deps workflow published; `--build` (and macOS before an archive is pinned) runs
//! `deps/build-macos.sh`. Linux always builds, with `deps/build-linux.sh`. Windows is cross-built
//! by `deps/build-windows.sh` on macOS or Linux.

use std::path::{Path, PathBuf};
use std::process::Command;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives one level below the workspace root")
        .to_path_buf()
}

fn target_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| workspace_root().join("target"))
}

/// Platform directory name under `target/deps`.
fn platform_for(arch: &str, os: &str) -> Option<String> {
    match (os, arch) {
        ("macos", "aarch64" | "arm64") => Some("macos-arm64".into()),
        ("macos", "x86_64") => Some("macos-x86_64".into()),
        ("windows", "x86_64") => Some("windows-x64".into()),
        ("linux", "x86_64") => Some("linux-x64".into()),
        _ => None,
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let build = args.iter().any(|a| a == "--build");
    let arch = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(String::as_str)
        .unwrap_or(std::env::consts::ARCH);
    let platform = platform_for(arch, std::env::consts::OS)
        .ok_or_else(|| format!("no deps for {}-{arch}", std::env::consts::OS))?;
    let versions = read_versions()?;
    let out = target_dir().join("deps").join(&platform);
    let pinned = prebuilt(&versions, &platform)?;

    match (build, pinned) {
        (false, Some(archive)) => {
            fetch_archive(&archive.url, &archive.sha256, &out)?;
        }
        (_, _) if platform.starts_with("macos-") => {
            run_script("build-macos.sh", platform.trim_start_matches("macos-"))?
        }
        (_, _) if platform.starts_with("linux-") => {
            run_script("build-linux.sh", platform.trim_start_matches("linux-"))?
        }
        (true, _) => {
            return Err("Windows deps are cross-built on macOS or Linux with \
                deps/build-windows.sh; the deps workflow publishes the archive"
                .into());
        }
        (false, None) => {
            return Err(format!(
                "no prebuilt archive is pinned for {platform} in deps/versions.toml. \
                 Run the deps workflow, then paste its sha256 into [prebuilt.{platform}]"
            ));
        }
    }
    let bytes = dir_size(&out)?;
    let max = max_output_bytes()?;
    println!(
        "{}: {:.1} MB (limit {:.0} MB)",
        out.display(),
        mb(bytes),
        mb(max)
    );
    if bytes > max {
        return Err(format!(
            "output is over the size limit of {:.0} MB",
            mb(max)
        ));
    }
    Ok(())
}

fn run_script(name: &str, arg: &str) -> Result<(), String> {
    let script = workspace_root().join("deps").join(name);
    let status = Command::new("bash")
        .arg(&script)
        .arg(arg)
        .status()
        .map_err(|e| format!("cannot start {}: {e}", script.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} failed ({status})", script.display()))
    }
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1_000_000.0
}

fn read_versions() -> Result<String, String> {
    std::fs::read_to_string(workspace_root().join("deps/versions.toml"))
        .map_err(|e| format!("cannot read deps/versions.toml: {e}"))
}

/// Reads `max_mb` from the `[output]` table of `deps/versions.toml`.
fn max_output_bytes() -> Result<u64, String> {
    parse_max_mb(&read_versions()?).map(|m| m * 1_000_000)
}

fn parse_max_mb(toml: &str) -> Result<u64, String> {
    let v = toml_string(toml, "output", "max_mb").ok_or("no max_mb in the [output] table")?;
    v.parse().map_err(|_| format!("bad max_mb value: {v}"))
}

/// Value of `key` in `[table]` for the flat `key = "value"` / `key = 12` lines of versions.toml.
/// Dotted table names such as `prebuilt.windows-x64` work. Arrays are not read.
fn toml_string(toml: &str, table: &str, key: &str) -> Option<String> {
    let mut in_table = false;
    for line in toml.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_table = line.trim_matches(|c| c == '[' || c == ']') == table;
        } else if in_table
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == key
        {
            return Some(v.trim().trim_matches('"').to_string());
        }
    }
    None
}

struct Archive {
    url: String,
    sha256: String,
}

/// The pinned prebuilt archive for a platform, or None while its sha256 is empty.
fn prebuilt(toml: &str, platform: &str) -> Result<Option<Archive>, String> {
    let table = format!("prebuilt.{platform}");
    let sha256 = toml_string(toml, &table, "sha256").unwrap_or_default();
    if sha256.is_empty() {
        return Ok(None);
    }
    let get = |t: &str, k: &str| {
        toml_string(toml, t, k).ok_or_else(|| format!("no {k} in [{t}] of deps/versions.toml"))
    };
    let (base, tag, file) = (
        get("prebuilt", "base_url")?,
        get("prebuilt", "tag")?,
        get(&table, "file")?,
    );
    Ok(Some(Archive {
        url: format!("{base}/{tag}/{file}"),
        sha256,
    }))
}

/// Downloads `url`, checks its sha256, and unpacks it into `dest` (replacing what was there).
/// The archive has `bin/` and `lib/` at its top level.
fn fetch_archive(url: &str, sha256: &str, dest: &Path) -> Result<(), String> {
    let cache = target_dir().join("deps-src");
    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let name = url.rsplit('/').next().unwrap_or("deps-archive");
    let file = cache.join(name);
    let part = cache.join(format!("{name}.part"));
    let curl = Command::new("curl")
        .args(["-fsSL", "-o"])
        .arg(&part)
        .arg(url)
        .status()
        .map_err(|e| format!("cannot start curl: {e}"))?;
    if !curl.success() {
        let _ = std::fs::remove_file(&part);
        return Err(format!("download failed: {url}"));
    }
    let got = sha256::hex_of_file(&part)?;
    if !got.eq_ignore_ascii_case(sha256) {
        let _ = std::fs::remove_file(&part);
        return Err(format!(
            "sha256 mismatch for {url}: expected {sha256}, got {got}"
        ));
    }
    std::fs::rename(&part, &file).map_err(|e| e.to_string())?;
    if dest.exists() {
        std::fs::remove_dir_all(dest).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    // Windows needs its own bsdtar for .zip; GNU tar in Git Bash cannot read it.
    let tar = if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        PathBuf::from(root).join("System32").join("tar.exe")
    } else {
        PathBuf::from("tar")
    };
    let status = Command::new(tar)
        .arg("-xf")
        .arg(&file)
        .arg("-C")
        .arg(dest)
        .status()
        .map_err(|e| format!("cannot start tar: {e}"))?;
    if !status.success() {
        return Err(format!("cannot unpack {}", file.display()));
    }
    Ok(())
}

pub(crate) mod sha256 {
    use std::path::Path;

    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    /// SHA-256 of `data` as lowercase hex. Hand-written so xtask needs no hashing crate or
    /// platform tool (macOS has shasum, Windows has certutil).
    pub fn hex(data: &[u8]) -> String {
        let mut h: [u32; 8] = [
            0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
            0x5be0cd19,
        ];
        let mut msg = data.to_vec();
        msg.push(0x80);
        while msg.len() % 64 != 56 {
            msg.push(0);
        }
        msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
        for block in msg.chunks(64) {
            let mut w = [0u32; 64];
            for (i, c) in block.chunks(4).enumerate() {
                w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[i - 7])
                    .wrapping_add(s1);
            }
            let mut v = h;
            for i in 0..64 {
                let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
                let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
                let t1 = v[7]
                    .wrapping_add(s1)
                    .wrapping_add(ch)
                    .wrapping_add(K[i])
                    .wrapping_add(w[i]);
                let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
                let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
                let t2 = s0.wrapping_add(maj);
                v = [
                    t1.wrapping_add(t2),
                    v[0],
                    v[1],
                    v[2],
                    v[3].wrapping_add(t1),
                    v[4],
                    v[5],
                    v[6],
                ];
            }
            for (a, b) in h.iter_mut().zip(v) {
                *a = a.wrapping_add(b);
            }
        }
        h.iter().map(|x| format!("{x:08x}")).collect()
    }

    pub fn hex_of_file(path: &Path) -> Result<String, String> {
        std::fs::read(path)
            .map(|d| hex(&d))
            .map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Reads the import and export tables of a PE file (DLL or EXE), so the Windows output can be
/// checked on any host without dumpbin. The Windows packager uses it too.
pub(crate) mod pe {
    fn u16_at(d: &[u8], o: usize) -> Option<usize> {
        Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?) as usize)
    }
    fn u32_at(d: &[u8], o: usize) -> Option<usize> {
        Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?) as usize)
    }
    fn cstr(d: &[u8], o: usize) -> Option<String> {
        let rest = d.get(o..)?;
        let end = rest.iter().position(|&b| b == 0)?;
        Some(String::from_utf8_lossy(&rest[..end]).into_owned())
    }

    struct Layout<'a> {
        data: &'a [u8],
        /// (virtual address, virtual size, raw pointer, raw size)
        sections: Vec<(usize, usize, usize, usize)>,
        /// Data directory entries: (rva, size).
        dirs: Vec<(usize, usize)>,
    }

    impl Layout<'_> {
        fn offset(&self, rva: usize) -> Option<usize> {
            self.sections
                .iter()
                .find(|(va, vs, _, rs)| rva >= *va && rva < va + (*vs).max(*rs))
                .map(|(va, _, raw, _)| raw + (rva - va))
        }
    }

    fn parse(data: &[u8]) -> Option<Layout<'_>> {
        if data.get(0..2)? != b"MZ" {
            return None;
        }
        let pe = u32_at(data, 0x3c)?;
        if data.get(pe..pe + 4)? != b"PE\0\0" {
            return None;
        }
        let nsections = u16_at(data, pe + 6)?;
        let opt_size = u16_at(data, pe + 20)?;
        let opt = pe + 24;
        let dir_start = match u16_at(data, opt)? {
            0x20b => opt + 112,
            0x10b => opt + 96,
            _ => return None,
        };
        let ndirs = u32_at(data, dir_start - 4)?.min(16);
        let dirs = (0..ndirs)
            .map(|i| {
                Some((
                    u32_at(data, dir_start + i * 8)?,
                    u32_at(data, dir_start + i * 8 + 4)?,
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        let table = opt + opt_size;
        let sections = (0..nsections)
            .map(|i| {
                let s = table + i * 40;
                Some((
                    u32_at(data, s + 12)?,
                    u32_at(data, s + 8)?,
                    u32_at(data, s + 20)?,
                    u32_at(data, s + 16)?,
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Layout {
            data,
            sections,
            dirs,
        })
    }

    /// DLL names in the import table, as written in the file.
    pub fn imports(data: &[u8]) -> Option<Vec<String>> {
        let l = parse(data)?;
        let (rva, _) = *l.dirs.get(1)?;
        if rva == 0 {
            return Some(Vec::new());
        }
        let mut at = l.offset(rva)?;
        let mut names = Vec::new();
        loop {
            let name_rva = u32_at(l.data, at + 12)?;
            if name_rva == 0 {
                return Some(names);
            }
            names.push(cstr(l.data, l.offset(name_rva)?)?);
            at += 20;
        }
    }

    /// The optional header's Subsystem: 2 is a window program, 3 a console program.
    pub fn subsystem(data: &[u8]) -> Option<u16> {
        let pe = u32_at(data, 0x3c)?;
        u16_at(data, pe + 24 + 68).map(|v| v as u16)
    }

    /// Exported function names.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn exports(data: &[u8]) -> Option<Vec<String>> {
        let l = parse(data)?;
        let (rva, _) = *l.dirs.first()?;
        if rva == 0 {
            return Some(Vec::new());
        }
        let dir = l.offset(rva)?;
        let count = u32_at(l.data, dir + 24)?;
        if count == 0 {
            return Some(Vec::new());
        }
        let names = l.offset(u32_at(l.data, dir + 32)?)?;
        (0..count)
            .map(|i| cstr(l.data, l.offset(u32_at(l.data, names + i * 4)?)?))
            .collect()
    }

    /// Builds a minimal PE32+ image for tests: one `.idata` section with the given import
    /// names and one export name list in the same section.
    #[cfg(test)]
    pub fn build_test_image(imports: &[&str], exports: &[&str]) -> Vec<u8> {
        let va = 0x1000usize;
        let raw = 0x400usize;
        // Section layout: import descriptors, then export directory, then strings.
        let imp_size = (imports.len() + 1) * 20;
        let exp_off = imp_size;
        let exp_dir = 40usize;
        let names_arr = exp_off + exp_dir;
        let strings = names_arr + exports.len() * 4;
        let mut sec = vec![0u8; strings];
        let mut tail = Vec::new();
        let str_rva = |s: &str, tail: &mut Vec<u8>| -> u32 {
            let rva = (va + strings + tail.len()) as u32;
            tail.extend_from_slice(s.as_bytes());
            tail.push(0);
            rva
        };
        for (i, name) in imports.iter().enumerate() {
            let rva = str_rva(name, &mut tail);
            sec[i * 20 + 12..i * 20 + 16].copy_from_slice(&rva.to_le_bytes());
        }
        sec[exp_off + 24..exp_off + 28].copy_from_slice(&(exports.len() as u32).to_le_bytes());
        sec[exp_off + 32..exp_off + 36].copy_from_slice(&((va + names_arr) as u32).to_le_bytes());
        for (i, name) in exports.iter().enumerate() {
            let rva = str_rva(name, &mut tail);
            sec[names_arr + i * 4..names_arr + i * 4 + 4].copy_from_slice(&rva.to_le_bytes());
        }
        sec.extend_from_slice(&tail);
        let mut d = vec![0u8; raw];
        d[0..2].copy_from_slice(b"MZ");
        let pe = 0x80usize;
        d[0x3c..0x40].copy_from_slice(&(pe as u32).to_le_bytes());
        d[pe..pe + 4].copy_from_slice(b"PE\0\0");
        d[pe + 6..pe + 8].copy_from_slice(&1u16.to_le_bytes());
        d[pe + 20..pe + 22].copy_from_slice(&240u16.to_le_bytes());
        let opt = pe + 24;
        d[opt..opt + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        d[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());
        let dirs = opt + 112;
        d[dirs..dirs + 4].copy_from_slice(&((va + exp_off) as u32).to_le_bytes());
        d[dirs + 8..dirs + 12].copy_from_slice(&(va as u32).to_le_bytes());
        let s = opt + 240;
        d[s + 8..s + 12].copy_from_slice(&(sec.len() as u32).to_le_bytes());
        d[s + 12..s + 16].copy_from_slice(&(va as u32).to_le_bytes());
        d[s + 16..s + 20].copy_from_slice(&(sec.len() as u32).to_le_bytes());
        d[s + 20..s + 24].copy_from_slice(&(raw as u32).to_le_bytes());
        d.extend_from_slice(&sec);
        d
    }
}

/// Sum of regular file sizes. Version symlinks are skipped so they count once.
fn dir_size(dir: &Path) -> Result<u64, String> {
    let mut total = 0;
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let meta = std::fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
        if meta.is_dir() {
            total += dir_size(&entry.path())?;
        } else if meta.is_file() {
            total += meta.len();
        }
    }
    Ok(total)
}

#[cfg(test)]
fn parse_otool_deps(otool: &str) -> Vec<String> {
    otool
        .lines()
        .skip(1)
        .filter_map(|l| l.trim().split(" (").next())
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// Every name in `ffprobe -formats -codecs -filters -devices` output. Format lists such as
/// `mov,mp4,m4a` split on commas, so each name is one entry.
#[cfg(test)]
fn listed_names(ffprobe: &str) -> std::collections::BTreeSet<String> {
    ffprobe
        .split(|c: char| c.is_whitespace() || c == ',' || c == '(' || c == ')')
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn max_mb_is_read_from_the_output_table() {
        let toml = "[ffmpeg]\nmax_mb = 1\n[output]\n# note\nmax_mb = 45\n";
        assert_eq!(parse_max_mb(toml), Ok(45));
        assert!(parse_max_mb("[ffmpeg]\nmax_mb = 1\n").is_err());
        assert!(parse_max_mb("[output]\nmax_mb = lots\n").is_err());
    }

    /// SPEC 5.8: RTSP, RTMP and SRT open in mpv through FFmpeg, TLS from the OS on each target.
    #[test]
    fn ffmpeg_build_lists_the_stream_protocols() {
        let v: toml::Table = toml::from_str(&read_versions().unwrap()).unwrap();
        let list = |key: &str| -> Vec<String> {
            v["ffmpeg"][key]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_owned())
                .collect()
        };
        let named = |flags: &[String], flag: &str| -> BTreeSet<String> {
            flags
                .iter()
                .filter_map(|f| f.strip_prefix(&format!("--enable-{flag}=")))
                .flat_map(|v| v.split(',').map(str::to_owned).collect::<Vec<_>>())
                .collect()
        };
        let all = list("configure");
        let protocols = named(&all, "protocol");
        for p in [
            "file", "pipe", "udp", "tcp", "rtp", "rtmp", "rtmps", "tls", "libsrt",
        ] {
            assert!(protocols.contains(p), "protocol {p} missing: {protocols:?}");
        }
        // Every demuxer is built unless the list says otherwise.
        let demuxers = named(&all, "demuxer");
        if all.iter().any(|f| f == "--disable-demuxers") {
            for d in ["rtsp", "rtp", "sdp", "flv", "mpegts"] {
                assert!(demuxers.contains(d), "demuxer {d} missing");
            }
        }
        assert!(all.iter().any(|f| f == "--enable-libsrt"));
        assert!(
            list("configure_macos")
                .iter()
                .any(|f| f == "--enable-securetransport")
        );
        assert!(
            list("configure_windows")
                .iter()
                .any(|f| f == "--enable-schannel")
        );
        // OpenSSL and GnuTLS would be a second TLS stack to ship.
        assert!(
            !all.iter()
                .any(|f| f.contains("openssl") || f.contains("gnutls"))
        );
        for lib in ["srt", "mbedtls"] {
            let t = v[lib]
                .as_table()
                .unwrap_or_else(|| panic!("[{lib}] missing"));
            for key in ["version", "git", "tag", "commit"] {
                assert!(t.contains_key(key), "[{lib}] has no {key}");
            }
            assert_eq!(t["commit"].as_str().unwrap().len(), 40, "[{lib}] commit");
        }
    }

    /// A moved tag or a changed archive must not enter the package unseen.
    #[test]
    fn every_downloaded_source_is_pinned() {
        let v: toml::Table = toml::from_str(&read_versions().unwrap()).unwrap();
        let hex = |t: &toml::Value, key: &str, len: usize| {
            t.get(key).and_then(|x| x.as_str()).is_some_and(|x| {
                x.len() == len && x.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            })
        };
        let mut seen = 0;
        for (name, t) in &v {
            let (place, pinned) = if let Some(url) = t.get("url") {
                (url, hex(t, "sha256", 64))
            } else if let Some(git) = t.get("git") {
                (git, hex(t, "commit", 40))
            } else {
                continue;
            };
            seen += 1;
            assert!(pinned, "[{name}] has no full hash");
            assert!(
                place.as_str().unwrap().starts_with("https://"),
                "[{name}] {place}"
            );
        }
        assert!(seen > 10, "only {seen} sources");
    }

    /// The notices say that FFmpeg ships under the LGPL 2.1 with no GPL or nonfree part.
    #[test]
    fn ffmpeg_build_stays_lgpl() {
        let v: toml::Table = toml::from_str(&read_versions().unwrap()).unwrap();
        for (key, flags) in v["ffmpeg"].as_table().unwrap() {
            for flag in flags.as_array().into_iter().flatten() {
                let flag = flag.as_str().unwrap();
                // LGPL 3 is allowed only where no package ships.
                let refused: &[&str] = match key.as_str() {
                    "configure_linux" => &["gpl", "nonfree"],
                    _ => &["gpl", "nonfree", "version3"],
                };
                let part = flag.strip_prefix("--enable-");
                assert!(!part.is_some_and(|p| refused.contains(&p)), "{key}: {flag}");
            }
        }
    }

    #[test]
    fn otool_output_gives_one_path_per_library() {
        let out = "bin/ffprobe:\n\t@rpath/libavcodec.62.dylib (compatibility version 62.0.0, current version 62.1.100)\n\t/usr/lib/libSystem.B.dylib (compatibility version 1.0.0, current version 1351.0.0)\n";
        assert_eq!(
            parse_otool_deps(out),
            vec!["@rpath/libavcodec.62.dylib", "/usr/lib/libSystem.B.dylib"]
        );
    }

    #[test]
    #[cfg(test)]
    fn listed_names_splits_format_lists_and_decoder_lists() {
        let out =
            " D  mov,mp4,m4a,3gp,3g2,mj2 QuickTime / MOV\n DEV.LS mp2 MP2 (decoders: mp2float )\n";
        let names = listed_names(out);
        for want in ["mov", "mp4", "mj2", "mp2", "mp2float"] {
            assert!(names.contains(want), "missing {want}");
        }
    }

    /// Decoder names from `ffmpeg -decoders`: the second word of each line below the legend.
    fn decoder_names(listing: &str) -> std::collections::BTreeSet<String> {
        listing
            .lines()
            .skip_while(|l| l.trim() != "------")
            .skip(1)
            .filter_map(|l| l.split_whitespace().nth(1).map(str::to_string))
            .collect()
    }

    #[test]
    fn decoder_names_read_the_name_column_only() {
        let out = "Decoders:\n V..... = Video\n A..... = Audio\n ------\n V....D dnxhd                VC3/DNxHD\n A....D pcm_s16le            PCM signed 16-bit little-endian\n";
        let names = decoder_names(out);
        let want: std::collections::BTreeSet<String> =
            ["dnxhd", "pcm_s16le"].map(String::from).into();
        assert_eq!(names, want);
        // No separator means no list: a legend alone gives no names.
        assert!(decoder_names(" V..... = Video\n V....D dnxhd x\n").is_empty());
    }

    /// The bundled ffmpeg of this host. A host with no pinned build reports a skip.
    #[test]
    #[ignore = "long"]
    fn pinned_ffmpeg_has_dnxhd() {
        let Some(platform) = platform_for(std::env::consts::ARCH, std::env::consts::OS) else {
            crate::package::report_skip("pinned_ffmpeg_has_dnxhd", "no pinned deps for this OS");
            return;
        };
        let bin = target_dir().join("deps").join(platform).join("bin");
        let exe = bin.join(if cfg!(windows) {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        });
        assert!(
            exe.is_file(),
            "run `cargo xtask deps` first: {} is missing",
            exe.display()
        );
        let out = Command::new(&exe)
            .args(["-hide_banner", "-decoders"])
            .output()
            .unwrap_or_else(|e| panic!("{}: {e}", exe.display()));
        assert!(out.status.success(), "{}: {}", exe.display(), out.status);
        let names = decoder_names(&String::from_utf8_lossy(&out.stdout));
        assert!(names.contains("prores"), "listing not parsed: {names:?}");
        assert!(names.contains("dnxhd"), "no dnxhd decoder in {names:?}");
    }

    /// The filters of ticket 104 (a .cube LUT through `vf=lavfi`). Both must stay in the
    /// whitelist; the other filters of the list are not for this test.
    #[test]
    fn filter_whitelist_has_lut3d() {
        let toml = read_versions().unwrap();
        let line = toml
            .lines()
            .find_map(|l| l.trim().strip_prefix("\"--enable-filter="))
            .expect("an --enable-filter line");
        let filters: Vec<&str> = line.trim_end_matches(['"', ',']).split(',').collect();
        for f in ["lut3d", "colorspace"] {
            assert!(filters.contains(&f), "{f} is not in --enable-filter");
        }
        // The whitelist has no duplicates: a repeated name hides a bad merge.
        let mut sorted = filters.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), filters.len(), "a filter is listed twice");
    }

    /// The loudness scan of ALL TRACKS fails on a build that lacks one of these.
    #[test]
    fn filter_whitelist_has_the_track_padding() {
        let toml = read_versions().unwrap();
        let line = toml
            .lines()
            .find_map(|l| l.trim().strip_prefix("\"--enable-filter="))
            .expect("an --enable-filter line");
        let filters: Vec<&str> = line.trim_end_matches(['"', ',']).split(',').collect();
        for f in ["aresample", "apad", "channelmap", "amerge", "asetpts"] {
            assert!(filters.contains(&f), "{f} is not in --enable-filter");
        }
    }

    /// The bundled ffmpeg of this host, or `None` on a host with no pinned build.
    fn pinned_ffmpeg(test: &str) -> Option<PathBuf> {
        let Some(platform) = platform_for(std::env::consts::ARCH, std::env::consts::OS) else {
            crate::package::report_skip(test, "no pinned deps for this OS");
            return None;
        };
        let exe = target_dir()
            .join("deps")
            .join(platform)
            .join(if cfg!(windows) {
                "bin/ffmpeg.exe"
            } else {
                "bin/ffmpeg"
            });
        assert!(
            exe.is_file(),
            "run `cargo xtask deps` first: {} is missing",
            exe.display()
        );
        Some(exe)
    }

    /// A 2x2x2 LUT that inverts every color. Red changes fastest in a .cube table.
    const INVERT_CUBE: &str =
        "TITLE \"invert\"\nLUT_3D_SIZE 2\n1 1 1\n0 1 1\n1 0 1\n0 0 1\n1 1 0\n0 1 0\n1 0 0\n0 0 0\n";

    /// One frame of the generated PNG goes through `lut3d` in the pinned build. A good table
    /// runs; a short table fails, so the filter does read the file. The pinned build has no
    /// raw video muxer, so the changed pixels are checked in the player test of ticket 104.
    #[test]
    #[ignore = "long"]
    fn ffmpeg_applies_a_cube_lut_to_a_frame() {
        let Some(ffmpeg) = pinned_ffmpeg("ffmpeg_applies_a_cube_lut_to_a_frame") else {
            return;
        };
        let png = target_dir().join("test-media/still.png");
        assert!(png.is_file(), "run `cargo xtask gen-media` first");
        let dir = target_dir().join("test-lut");
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("invert.cube");
        let short = dir.join("short.cube");
        std::fs::write(&good, INVERT_CUBE).unwrap();
        std::fs::write(&short, "LUT_3D_SIZE 2\n1 1 1\n0 1 1\n").unwrap();
        let run = |cube: &Path| {
            // A path in a filter argument needs its colon and backslash escaped (Windows).
            let file = cube
                .to_string_lossy()
                .replace('\\', "/")
                .replace(':', "\\:");
            Command::new(&ffmpeg)
                .args(["-nostdin", "-hide_banner", "-v", "error", "-i"])
                .arg(&png)
                .args(["-vf", &format!("format=rgb24,lut3d=file='{file}'")])
                .args(["-frames:v", "1", "-f", "null", "-"])
                .output()
                .unwrap_or_else(|e| panic!("{}: {e}", ffmpeg.display()))
        };
        let ok = run(&good);
        assert!(
            ok.status.success(),
            "{}",
            String::from_utf8_lossy(&ok.stderr)
        );
        let bad = run(&short);
        assert!(!bad.status.success(), "a short LUT must not load");
        let filters = Command::new(&ffmpeg)
            .args(["-hide_banner", "-filters"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&filters.stdout);
        for f in ["lut3d", "colorspace"] {
            assert!(
                text.lines().any(|l| l.split_whitespace().nth(1) == Some(f)),
                "no {f} filter"
            );
        }
    }

    /// The size gate on the host platform, so one name covers the filter and codec additions.
    #[test]
    #[ignore = "long"]
    fn package_size_within_budget() {
        let Some(platform) = platform_for(std::env::consts::ARCH, std::env::consts::OS) else {
            crate::package::report_skip("package_size_within_budget", "no pinned deps for this OS");
            return;
        };
        let dir = target_dir().join("deps").join(&platform);
        let bytes = dir_size(&dir).unwrap();
        let max = max_output_bytes().unwrap();
        println!(
            "{platform} output: {:.1} MB of {:.0} MB",
            bytes as f64 / 1e6,
            max as f64 / 1e6
        );
        assert!(bytes < max, "{bytes} bytes is over {max}");
    }

    #[test]
    fn platform_names_cover_macos_windows_and_linux_x64() {
        assert_eq!(
            platform_for("aarch64", "macos").as_deref(),
            Some("macos-arm64")
        );
        assert_eq!(
            platform_for("x86_64", "macos").as_deref(),
            Some("macos-x86_64")
        );
        assert_eq!(
            platform_for("x86_64", "windows").as_deref(),
            Some("windows-x64")
        );
        assert_eq!(
            platform_for("x86_64", "linux").as_deref(),
            Some("linux-x64")
        );
        assert_eq!(platform_for("aarch64", "linux"), None);
    }

    #[test]
    fn dir_size_counts_files_once_and_skips_symlinks() {
        let dir = std::env::temp_dir().join(format!("anyplay-dirsize-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a"), [0u8; 10]).unwrap();
        std::fs::write(dir.join("sub/b"), [0u8; 5]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join("a"), dir.join("link")).unwrap();
        assert_eq!(dir_size(&dir), Ok(15));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Tests below need the output of `cargo xtask deps`. Run them with
    /// `cargo test -p xtask -- --ignored deps_macos`.
    #[cfg(target_os = "macos")]
    mod macos_output {
        use super::*;

        fn out_dir() -> PathBuf {
            let p = target_dir().join("deps/macos-arm64");
            assert!(
                p.is_dir(),
                "run `cargo xtask deps` first: {} is missing",
                p.display()
            );
            p
        }

        fn real_files(dir: &Path) -> Vec<PathBuf> {
            let mut files = Vec::new();
            for sub in ["bin", "lib"] {
                for entry in std::fs::read_dir(dir.join(sub)).unwrap() {
                    let path = entry.unwrap().path();
                    if !std::fs::symlink_metadata(&path)
                        .unwrap()
                        .file_type()
                        .is_symlink()
                    {
                        files.push(path);
                    }
                }
            }
            files
        }

        fn lib(dir: &Path, stem: &str) -> PathBuf {
            let found: Vec<_> = real_files(dir)
                .into_iter()
                .filter(|p| {
                    let n = p.file_name().unwrap().to_string_lossy();
                    n.starts_with(stem) && n.ends_with(".dylib")
                })
                .collect();
            assert_eq!(
                found.len(),
                1,
                "expected one real {stem}*.dylib, got {found:?}"
            );
            found.into_iter().next().unwrap()
        }

        fn run_tool(program: &Path, args: &[&str]) -> String {
            let out = Command::new(program).args(args).output().unwrap();
            assert!(
                out.status.success(),
                "{} {args:?}: {}",
                program.display(),
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).into_owned()
        }

        fn otool_l(file: &Path) -> Vec<String> {
            parse_otool_deps(&run_tool(
                Path::new("otool"),
                &["-L", file.to_str().unwrap()],
            ))
        }

        const FFMPEG_LIBS: [&str; 6] = [
            "libavcodec",
            "libavformat",
            "libavutil",
            "libavfilter",
            "libswscale",
            "libswresample",
        ];

        #[test]
        #[ignore = "long"]
        fn deps_macos_layout() {
            let dir = out_dir();
            let mpv = lib(&dir, "libmpv");
            let consumers = [mpv, dir.join("bin/ffprobe"), dir.join("bin/ffmpeg")];
            let mut seen: Vec<Vec<String>> = Vec::new();
            for consumer in &consumers {
                assert!(consumer.is_file(), "{} is missing", consumer.display());
                let deps = otool_l(consumer);
                let ff: Vec<String> = deps
                    .iter()
                    .filter(|d| {
                        FFMPEG_LIBS
                            .iter()
                            .any(|l| d.starts_with(&format!("@rpath/{l}.")))
                    })
                    .cloned()
                    .collect();
                for want in FFMPEG_LIBS {
                    assert!(
                        ff.iter().any(|d| d.starts_with(&format!("@rpath/{want}."))),
                        "{} does not link {want} by @rpath: {deps:?}",
                        consumer.display()
                    );
                }
                seen.push(ff);
            }
            // Each @rpath name must resolve to a file in lib/ (the version symlink counts).
            for dep in seen.iter().flatten() {
                let name = dep.trim_start_matches("@rpath/");
                assert!(
                    dir.join("lib").join(name).exists(),
                    "{dep} has no file in lib/"
                );
            }
            // ffprobe and ffmpeg link the same set as each other.
            assert_eq!(seen[1], seen[2]);
            for file in real_files(&dir) {
                for d in otool_l(&file) {
                    // Own libraries by @rpath, everything else from the OS. A path under
                    // Homebrew or the build tree would break on another machine.
                    let own = d.starts_with("@rpath/");
                    let system = d.starts_with("/usr/lib/") || d.starts_with("/System/");
                    assert!(own || system, "{} links {d}", file.display());
                }
            }
        }

        #[test]
        #[ignore = "long"]
        fn deps_macos_no_second_ffmpeg() {
            let dir = out_dir();
            let exporters: Vec<_> = real_files(&dir)
                .into_iter()
                .filter(|f| {
                    let nm = run_tool(Path::new("nm"), &["-gU", f.to_str().unwrap()]);
                    nm.lines().any(|l| l.ends_with(" T _avcodec_version"))
                })
                .collect();
            assert_eq!(
                exporters.len(),
                1,
                "files exporting avcodec_version: {exporters:?}"
            );
            assert!(
                exporters[0]
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("libavcodec")
            );
        }

        #[test]
        #[ignore = "long"]
        fn deps_macos_formats() {
            let ffprobe = out_dir().join("bin/ffprobe");
            // ffprobe prints only the first of several list options, so ask once for each.
            let list = |opt: &str| listed_names(&run_tool(&ffprobe, &["-hide_banner", opt]));
            let (formats, codecs, decoders, filters, devices) = (
                list("-formats"),
                list("-codecs"),
                list("-decoders"),
                list("-filters"),
                list("-devices"),
            );
            // SPEC section 2. MP4 is part of the mov demuxer and MKV is matroska. `-codecs`
            // lists every codec FFmpeg knows, so decoders and demuxers are checked too.
            let want = |set: &BTreeSet<String>, names: &[&str]| -> Vec<String> {
                names
                    .iter()
                    .filter(|n| !set.contains(**n))
                    .map(|n| n.to_string())
                    .collect()
            };
            let mut missing = Vec::new();
            missing.extend(want(&formats, &["mov", "mp4", "matroska", "mxf", "avi"]));
            missing.extend(want(
                &codecs,
                &[
                    "h264",
                    "hevc",
                    "prores",
                    "mp2",
                    "mp3",
                    "aac",
                    "ac3",
                    "eac3",
                    "alac",
                    "flac",
                    "opus",
                    "mjpeg",
                    "rawvideo",
                    "mpeg4",
                    "msmpeg4v3",
                    "h263",
                    "dvvideo",
                    "v210",
                    "v210x",
                    "pcm_s16le",
                    "pcm_s24le",
                    "pcm_s32le",
                    "pcm_f32le",
                ],
            ));
            missing.extend(want(
                &decoders,
                &[
                    "h264",
                    "hevc",
                    "prores",
                    "dnxhd",
                    "mjpeg",
                    "rawvideo",
                    "mpeg4",
                    "msmpeg4v1",
                    "msmpeg4v2",
                    "msmpeg4",
                    "h263",
                    "dvvideo",
                    "v210",
                    "v210x",
                    "r210",
                    "adpcm_ms",
                    "adpcm_ima_wav",
                    "aac",
                    "ac3",
                    "eac3",
                    "mp2float",
                    "mp3float",
                    "alac",
                    "flac",
                    "opus",
                    "pcm_s16le",
                    "pcm_s16be",
                    "pcm_s24le",
                    "pcm_s24be",
                    "pcm_s32le",
                    "pcm_s32be",
                    "pcm_f32le",
                    "pcm_f32be",
                    "pcm_f64le",
                ],
            ));
            missing.extend(want(
                &filters,
                &[
                    "amerge",
                    "apad",
                    "astats",
                    "ebur128",
                    "ametadata",
                    "pan",
                    "aresample",
                    "aformat",
                    "asplit",
                    "asetnsamples",
                    "anullsink",
                    "channelmap",
                ],
            ));
            missing.extend(want(&devices, &["avfoundation"]));
            assert!(
                missing.is_empty(),
                "missing from ffprobe output: {missing:?}"
            );
        }

        #[test]
        #[ignore = "long"]
        fn deps_macos_protocols() {
            // The tap writes ametadata to udp://127.0.0.1; the scan uses files and `-progress pipe:1`.
            // RTSP, RTMP and SRT are the streams of SPEC 5.8; rtsp brings http, TLS brings dtls.
            let ffprobe = out_dir().join("bin/ffprobe");
            let text = run_tool(&ffprobe, &["-hide_banner", "-protocols"]);
            let input: BTreeSet<String> = text
                .lines()
                .skip_while(|l| !l.starts_with("Input:"))
                .skip(1)
                .take_while(|l| !l.starts_with("Output:"))
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            let want = [
                "file", "pipe", "udp", "tcp", "rtp", "rtmp", "rtmps", "tls", "srt",
            ];
            let allowed: BTreeSet<String> = want
                .iter()
                .chain(&["http", "dtls"])
                .map(|p| p.to_string())
                .collect();
            for p in want {
                assert!(input.contains(p), "protocol {p} missing: {input:?}");
            }
            assert!(input.is_subset(&allowed), "{input:?}");
        }

        #[test]
        #[ignore = "long"]
        fn deps_macos_size() {
            let bytes = dir_size(&out_dir()).unwrap();
            let max = max_output_bytes().unwrap();
            println!("macos-arm64 output: {:.1} MB", mb(bytes));
            assert!(bytes < max, "{:.1} MB is over {:.0} MB", mb(bytes), mb(max));
        }

        #[test]
        #[ignore = "long"]
        fn deps_macos_runs_and_targets_macos_13() {
            let dir = out_dir();
            for tool in ["ffprobe", "ffmpeg"] {
                let v = run_tool(&dir.join("bin").join(tool), &["-version"]);
                assert!(v.contains("9.1"), "{tool}: {v}");
            }
            for file in real_files(&dir) {
                let l = run_tool(Path::new("otool"), &["-l", file.to_str().unwrap()]);
                let minos = l
                    .lines()
                    .find(|l| l.trim_start().starts_with("minos"))
                    .map(str::trim);
                assert_eq!(minos, Some("minos 13.0"), "{}", file.display());
            }
        }
    }
}

#[cfg(test)]
mod fetch_tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn a_change_of_the_aja_shim_makes_a_new_stamp() {
        let root = std::env::temp_dir().join(format!("anyplay-shim-{}", std::process::id()));
        let shim = root.join("crates/aja/shim");
        std::fs::create_dir_all(&shim).unwrap();
        // The scripts run on macOS and Linux, and a computer can lack a Python with tomllib.
        let hash = |name: &str| {
            let out = Command::new("bash")
                .arg("-c")
                .arg("sect_hash() { echo same; }; eval \"$(sed -n '/^stamp_hash()/,/^}/p' \"$1\")\"; ROOT=$2 stamp_hash $3")
                .arg("bash")
                .arg(workspace_root().join("deps/common.sh"))
                .arg(&root)
                .arg(name)
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        std::fs::write(shim.join("a.cpp"), "one").unwrap();
        let (aja, srt) = (hash("ajantv2"), hash("srt"));
        assert_eq!(hash("ajantv2"), aja);
        std::fs::write(shim.join("a.cpp"), "two").unwrap();
        assert_ne!(hash("ajantv2"), aja);
        assert_eq!(hash("srt"), srt);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_macos_cache_keys_include_the_aja_shim() {
        let ci =
            std::fs::read_to_string(workspace_root().join(".github/workflows/ci.yml")).unwrap();
        let keys: Vec<&str> = ci
            .lines()
            .filter(|l| l.contains("key: native-macos"))
            .collect();
        assert!(!keys.is_empty());
        for key in keys {
            assert!(key.contains("'crates/aja/shim/**'"), "{key}");
        }
    }

    const SAMPLE: &str = "[prebuilt]\nbase_url = \"https://example.test/dl\"\ntag = \"deps-7\"\n\n[prebuilt.windows-x64]\nfile = \"w.zip\"\nsha256 = \"\"\n\n[prebuilt.macos-arm64]\nfile = \"m.tar.gz\"\nsha256 = \"abc123\"\n";

    #[test]
    fn sha256_matches_the_standard_vectors() {
        assert_eq!(
            sha256::hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256::hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // Two blocks, so the padding path that spills into a second block runs.
        assert_eq!(
            sha256::hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn prebuilt_is_none_until_a_hash_is_pinned() {
        assert!(prebuilt(SAMPLE, "windows-x64").unwrap().is_none());
        assert!(prebuilt(SAMPLE, "macos-x86_64").unwrap().is_none());
        let a = prebuilt(SAMPLE, "macos-arm64").unwrap().unwrap();
        assert_eq!(a.url, "https://example.test/dl/deps-7/m.tar.gz");
        assert_eq!(a.sha256, "abc123");
    }

    #[test]
    fn versions_toml_pins_every_platform_file() {
        let toml = read_versions().unwrap();
        for p in ["macos-arm64", "macos-x86_64", "windows-x64"] {
            let file = toml_string(&toml, &format!("prebuilt.{p}"), "file");
            assert!(file.is_some(), "no [prebuilt.{p}] file");
        }
    }

    #[test]
    fn photo_libraries_are_pinned_without_encoders() {
        let t: toml::Table = read_versions().unwrap().parse().unwrap();
        for lib in ["libraw", "libheif"] {
            let c = t.get(lib).unwrap_or_else(|| panic!("no [{lib}]"));
            let get = |k: &str| c.get(k).and_then(|v| v.as_str()).unwrap_or_default();
            assert!(!get("version").is_empty(), "{lib} version");
            assert!(get("url").starts_with("https://"), "{lib} url");
            let sha = get("sha256");
            assert!(
                sha.len() == 64 && sha.chars().all(|c| c.is_ascii_hexdigit()),
                "{lib} sha256"
            );
        }
        let list = |lib: &str, key: &str| -> Vec<String> {
            t[lib][key]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_owned())
                .collect()
        };
        let heif = list("libheif", "cmake");
        for want in [
            "-DWITH_FFMPEG_DECODER=ON",
            "-DENABLE_PLUGIN_LOADING=OFF",
            "-DBUILD_SHARED_LIBS=ON",
        ] {
            assert!(heif.iter().any(|f| f == want), "libheif: {want}");
        }
        // Decode only: every encoder and every codec but the FFmpeg plugin is off.
        for f in heif.iter().filter(|f| f.ends_with("=ON")) {
            assert!(
                !f.contains("ENCODER") && !f.contains("X265") && !f.contains("DAV1D"),
                "libheif: {f}"
            );
        }
        for key in ["configure", "configure_windows"] {
            let raw = list("libraw", key);
            for want in ["--disable-openmp", "--disable-examples"] {
                assert!(raw.iter().any(|f| f == want), "libraw {key}: {want}");
            }
        }
    }

    #[cfg(unix)]
    fn make_archive(dir: &Path, name: &str) -> PathBuf {
        std::fs::create_dir_all(dir.join("src/bin")).unwrap();
        std::fs::create_dir_all(dir.join("src/lib")).unwrap();
        std::fs::write(dir.join("src/bin/tool"), b"tool").unwrap();
        std::fs::write(dir.join("src/lib/lib.dylib"), b"lib").unwrap();
        let archive = dir.join(name);
        let st = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(dir.join("src"))
            .args(["bin", "lib"])
            .status()
            .unwrap();
        assert!(st.success());
        archive
    }

    #[cfg(unix)]
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("anyplay-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[cfg(unix)]
    #[test]
    fn deps_fetch_unpacks_an_archive_whose_hash_matches() {
        let dir = scratch("fetch-ok");
        let archive = make_archive(&dir, "anyplay-test-ok.tar.gz");
        let sha = sha256::hex_of_file(&archive).unwrap();
        let dest = dir.join("out");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("stale"), b"old").unwrap();
        fetch_archive(&format!("file://{}", archive.display()), &sha, &dest).unwrap();
        assert_eq!(std::fs::read(dest.join("bin/tool")).unwrap(), b"tool");
        assert!(dest.join("lib/lib.dylib").is_file());
        assert!(!dest.join("stale").exists(), "old output must be replaced");
        let _ = std::fs::remove_file(target_dir().join("deps-src/anyplay-test-ok.tar.gz"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn deps_fetch_rejects_a_wrong_hash_and_leaves_the_output_alone() {
        let dir = scratch("fetch-bad");
        let archive = make_archive(&dir, "anyplay-test-bad.tar.gz");
        let dest = dir.join("out");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("keep"), b"x").unwrap();
        let err = fetch_archive(
            &format!("file://{}", archive.display()),
            &"0".repeat(64),
            &dest,
        )
        .unwrap_err();
        assert!(err.contains("sha256 mismatch"), "{err}");
        assert!(dest.join("keep").is_file());
        assert!(
            !target_dir()
                .join("deps-src/anyplay-test-bad.tar.gz")
                .exists()
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn deps_fetch_reports_a_missing_download() {
        let dir = scratch("fetch-404");
        let err = fetch_archive(
            "file:///nonexistent/anyplay-none.tar.gz",
            &"0".repeat(64),
            &dir,
        )
        .unwrap_err();
        assert!(err.contains("download failed"), "{err}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod pe_tests {
    use super::pe;

    #[test]
    fn reads_import_and_export_names() {
        let img = pe::build_test_image(&["KERNEL32.dll", "avcodec-63.dll"], &["mpv_create", "b"]);
        assert_eq!(
            pe::imports(&img).unwrap(),
            vec!["KERNEL32.dll", "avcodec-63.dll"]
        );
        assert_eq!(pe::exports(&img).unwrap(), vec!["mpv_create", "b"]);
    }

    #[test]
    fn empty_tables_give_empty_lists() {
        let img = pe::build_test_image(&[], &[]);
        assert!(pe::imports(&img).unwrap().is_empty());
        assert!(pe::exports(&img).unwrap().is_empty());
    }

    #[test]
    fn rejects_data_that_is_not_a_pe_file() {
        assert!(pe::imports(b"hello").is_none());
        assert!(pe::exports(&[0u8; 512]).is_none());
        let mut img = pe::build_test_image(&["a.dll"], &[]);
        img.truncate(200);
        assert!(
            pe::imports(&img).is_none(),
            "truncated image must not panic"
        );
    }
}

/// Checks of the Windows output. They parse the PE files directly, so they also run on the
/// macOS host that cross-built it. Run: `cargo test -p xtask -- --ignored deps_windows`.
#[cfg(test)]
mod windows_output {
    use super::*;
    use std::collections::BTreeSet;

    const FFMPEG_DLLS: [&str; 6] = [
        "avcodec",
        "avformat",
        "avutil",
        "avfilter",
        "swscale",
        "swresample",
    ];

    /// DLLs that ship with Windows 10 and 11. Anything else must be one of our own files.
    const SYSTEM_DLLS: &[&str] = &[
        "kernel32.dll",
        "user32.dll",
        "gdi32.dll",
        "advapi32.dll",
        "shell32.dll",
        "ole32.dll",
        "oleaut32.dll",
        "ws2_32.dll",
        "bcrypt.dll",
        "msvcrt.dll",
        "shlwapi.dll",
        "winmm.dll",
        "avrt.dll",
        "dwmapi.dll",
        "opengl32.dll",
        "d3d9.dll",
        "dxgi.dll",
        "d3d11.dll",
        "dwrite.dll",
        "secur32.dll",
        "crypt32.dll",
        // Schannel (TLS for RTMPS) and libsrt.
        "ncrypt.dll",
        "wsock32.dll",
        "setupapi.dll",
        "version.dll",
        "imm32.dll",
        "comdlg32.dll",
        "shcore.dll",
        "uxtheme.dll",
        "rpcrt4.dll",
        "iphlpapi.dll",
        "ntdll.dll",
        "dxva2.dll",
    ];

    fn out_dir() -> PathBuf {
        let p = target_dir().join("deps/windows-x64");
        assert!(p.is_dir(), "build it first: {} is missing", p.display());
        p
    }

    fn bin_files(dir: &Path) -> Vec<PathBuf> {
        let mut v: Vec<_> = std::fs::read_dir(dir.join("bin"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        v.sort();
        v
    }

    fn name(p: &Path) -> String {
        p.file_name().unwrap().to_string_lossy().to_lowercase()
    }

    fn find(dir: &Path, prefix: &str, ext: &str) -> PathBuf {
        let found: Vec<_> = bin_files(dir)
            .into_iter()
            .filter(|p| name(p).starts_with(prefix) && name(p).ends_with(ext))
            .collect();
        assert_eq!(found.len(), 1, "expected one {prefix}*{ext}, got {found:?}");
        found.into_iter().next().unwrap()
    }

    fn imports_of(p: &Path) -> Vec<String> {
        pe::imports(&std::fs::read(p).unwrap())
            .unwrap_or_else(|| panic!("{} is not a PE file", p.display()))
            .into_iter()
            .map(|s| s.to_lowercase())
            .collect()
    }

    #[test]
    #[ignore = "long"]
    fn deps_windows_layout() {
        let dir = out_dir();
        let own: BTreeSet<String> = bin_files(&dir).iter().map(|p| name(p)).collect();
        let ffmpeg_dlls: Vec<String> = FFMPEG_DLLS
            .iter()
            .map(|l| name(&find(&dir, &format!("{l}-"), ".dll")))
            .collect();
        let consumers = [
            find(&dir, "libmpv-", ".dll"),
            find(&dir, "ffprobe", ".exe"),
            find(&dir, "ffmpeg", ".exe"),
        ];
        let mut seen: Vec<BTreeSet<String>> = Vec::new();
        for c in &consumers {
            let imports: BTreeSet<String> = imports_of(c).into_iter().collect();
            for dll in &ffmpeg_dlls {
                assert!(imports.contains(dll), "{} does not import {dll}", name(c));
            }
            seen.push(
                imports
                    .into_iter()
                    .filter(|i| ffmpeg_dlls.contains(i))
                    .collect(),
            );
        }
        assert_eq!(
            seen[1], seen[2],
            "ffprobe and ffmpeg import different FFmpeg DLLs"
        );
        for file in bin_files(&dir) {
            for imp in imports_of(&file) {
                let ok = own.contains(&imp)
                    || SYSTEM_DLLS.contains(&imp.as_str())
                    || imp.starts_with("api-ms-win-");
                assert!(
                    ok,
                    "{} imports {imp}, which is neither ours nor a system DLL",
                    name(&file)
                );
            }
        }
        for lib in [
            "lib/mpv.lib",
            "lib/mpv.def",
            "lib/srt.lib",
            "bin/libsrt.dll",
        ] {
            assert!(dir.join(lib).is_file(), "{lib} is missing");
        }
    }

    #[test]
    #[ignore = "long"]
    fn deps_windows_import_library_names_the_dll_and_its_exports() {
        let dir = out_dir();
        let dll = find(&dir, "libmpv-", ".dll");
        let lib = std::fs::read(dir.join("lib/mpv.lib")).unwrap();
        assert!(
            lib.starts_with(b"!<arch>\n"),
            "mpv.lib is not a COFF archive"
        );
        let contains =
            |hay: &[u8], needle: &str| hay.windows(needle.len()).any(|w| w == needle.as_bytes());
        assert!(
            contains(&lib, &name(&dll)),
            "mpv.lib does not name {}",
            name(&dll)
        );
        let exports = pe::exports(&std::fs::read(&dll).unwrap()).unwrap();
        for sym in [
            "mpv_client_api_version",
            "mpv_create",
            "mpv_render_context_create",
        ] {
            assert!(exports.iter().any(|e| e == sym), "{sym} not exported");
            assert!(contains(&lib, sym), "{sym} not in mpv.lib");
        }
    }

    #[test]
    #[ignore = "long"]
    fn deps_windows_photo_libraries() {
        let dir = out_dir();
        for (dll, lib, sym) in [
            ("bin/libraw_r.dll", "lib/raw_r.lib", "libraw_init"),
            ("bin/libheif.dll", "lib/heif.lib", "heif_get_version"),
        ] {
            let exports = pe::exports(&std::fs::read(dir.join(dll)).unwrap()).unwrap();
            assert!(
                exports.iter().any(|e| e == sym),
                "{sym} not exported by {dll}"
            );
            assert!(dir.join(lib).is_file(), "{lib} is missing");
        }
        // The photo crate compiles its shim against these.
        for h in ["include/libraw/libraw.h", "include/libheif/heif.h"] {
            assert!(dir.join(h).is_file(), "{h} is missing");
        }
        // libheif decodes through this build's libavcodec, not a codec of its own.
        let imports = imports_of(&dir.join("bin/libheif.dll"));
        assert!(
            imports.iter().any(|i| i.starts_with("avcodec-")),
            "{imports:?}"
        );
    }

    #[test]
    #[ignore = "long"]
    fn deps_windows_no_second_ffmpeg() {
        let dir = out_dir();
        let exporters: Vec<_> = bin_files(&dir)
            .into_iter()
            .filter(|p| {
                pe::exports(&std::fs::read(p).unwrap())
                    .is_some_and(|e| e.iter().any(|n| n == "avcodec_version"))
            })
            .collect();
        assert_eq!(
            exporters.len(),
            1,
            "files exporting avcodec_version: {exporters:?}"
        );
        assert!(name(&exporters[0]).starts_with("avcodec-"));
    }

    /// The `./configure` arguments that FFmpeg stores in avcodec: `--enable-x=a,b` as a set.
    fn configured(dir: &Path, flag: &str) -> BTreeSet<String> {
        let config = configured_text(dir);
        let prefix = format!("--enable-{flag}=");
        config
            .split_whitespace()
            .filter_map(|t| t.strip_prefix(prefix.as_str()))
            .flat_map(|v| {
                v.trim_matches('\'')
                    .split(',')
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The whole `./configure` string that FFmpeg stores in avcodec.
    fn configured_text(dir: &Path) -> String {
        let dll = std::fs::read(find(dir, "avcodec-", ".dll")).unwrap();
        let start = dll
            .windows(20)
            .position(|w| w == b"--disable-autodetect")
            .expect("configure string not found in avcodec");
        let begin = dll[..start]
            .iter()
            .rposition(|&b| b == 0)
            .map_or(0, |i| i + 1);
        let end = start + dll[start..].iter().position(|&b| b == 0).unwrap();
        String::from_utf8_lossy(&dll[begin..end]).into_owned()
    }

    fn missing(set: &BTreeSet<String>, want: &[&str]) -> Vec<String> {
        want.iter()
            .filter(|n| !set.contains(**n))
            .map(|n| n.to_string())
            .collect()
    }

    /// The meter tap's udp, files and pipes, and the network streams of SPEC 5.8.
    const STREAM_PROTOCOLS: [&str; 9] = [
        "file", "pipe", "udp", "tcp", "rtp", "rtmp", "rtmps", "tls", "libsrt",
    ];

    const FILTERS: [&str; 12] = [
        "amerge",
        "apad",
        "astats",
        "ebur128",
        "ametadata",
        "pan",
        "aresample",
        "aformat",
        "asplit",
        "asetnsamples",
        "anullsink",
        "channelmap",
    ];
    const DECODERS: [&str; 34] = [
        "h264",
        "hevc",
        "prores",
        "dnxhd",
        "mjpeg",
        "rawvideo",
        "mpeg4",
        "msmpeg4v1",
        "msmpeg4v2",
        "msmpeg4",
        "h263",
        "dvvideo",
        "v210",
        "v210x",
        "r210",
        "adpcm_ms",
        "adpcm_ima_wav",
        "aac",
        "ac3",
        "eac3",
        "mp2float",
        "mp3float",
        "alac",
        "flac",
        "opus",
        "pcm_s16le",
        "pcm_s16be",
        "pcm_s24le",
        "pcm_s24be",
        "pcm_s32le",
        "pcm_s32be",
        "pcm_f32le",
        "pcm_f32be",
        "pcm_f64le",
    ];

    #[test]
    #[ignore = "long"]
    fn deps_windows_formats() {
        let dir = out_dir();
        let mut missing_all = Vec::new();
        if cfg!(windows) {
            // Same check as deps_macos_formats, on the real tool.
            let ffprobe = find(&dir, "ffprobe", ".exe");
            let list = |opt: &str| {
                let out = Command::new(&ffprobe)
                    .args(["-hide_banner", opt])
                    .output()
                    .unwrap();
                assert!(out.status.success(), "ffprobe {opt} failed");
                let text = String::from_utf8_lossy(&out.stdout).into_owned();
                text.split(|c: char| c.is_whitespace() || ",()".contains(c))
                    .filter(|w| !w.is_empty())
                    .map(str::to_string)
                    .collect::<BTreeSet<_>>()
            };
            missing_all.extend(missing(
                &list("-formats"),
                &["mov", "mp4", "matroska", "mxf", "avi"],
            ));
            missing_all.extend(missing(&list("-decoders"), &DECODERS));
            missing_all.extend(missing(&list("-filters"), &FILTERS));
            missing_all.extend(missing(&list("-devices"), &["dshow"]));
            let protocols = list("-protocols");
            for p in STREAM_PROTOCOLS
                .iter()
                .map(|p| if *p == "libsrt" { "srt" } else { p })
            {
                assert!(protocols.contains(p), "protocol {p} missing");
            }
        } else {
            // No Windows runtime here: check the configure string stored in avcodec.
            // The wide build has no decoder or demuxer list; every native one is built in.
            // dav1d is the one library asked for by name.
            assert!(configured_text(&dir).contains("--enable-libdav1d"));
            assert!(configured(&dir, "decoder").is_empty());
            missing_all.extend(missing(&configured(&dir, "filter"), &FILTERS));
            missing_all.extend(missing(&configured(&dir, "indev"), &["dshow"]));
            let protocols = configured(&dir, "protocol");
            let want: BTreeSet<String> = STREAM_PROTOCOLS.map(String::from).into();
            assert_eq!(protocols, want);
        }
        assert!(missing_all.is_empty(), "missing: {missing_all:?}");
    }

    #[test]
    #[ignore = "long"]
    fn deps_windows_size() {
        let bytes = dir_size(&out_dir()).unwrap();
        let max = max_output_bytes().unwrap();
        println!("windows-x64 output: {:.1} MB", mb(bytes));
        assert!(bytes < max, "{:.1} MB is over {:.0} MB", mb(bytes), mb(max));
    }

    /// Needs the MSVC linker, so it runs on the Windows CI job only.
    #[cfg(windows)]
    #[test]
    #[ignore = "long"]
    fn deps_windows_links_from_msvc() {
        let dir = out_dir();
        let tmp = std::env::temp_dir().join(format!("anyplay-msvc-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let src = tmp.join("main.rs");
        std::fs::write(
            &src,
            "extern \"C\" { fn mpv_client_api_version() -> std::os::raw::c_ulong; }\n\
             fn main() { println!(\"{}\", unsafe { mpv_client_api_version() } >> 16); }\n",
        )
        .unwrap();
        let exe = tmp.join("probe.exe");
        let build = Command::new("rustc")
            .args(["--edition", "2021", "--target", "x86_64-pc-windows-msvc"])
            .arg(&src)
            .arg("-o")
            .arg(&exe)
            .arg("-L")
            .arg(format!("native={}", dir.join("lib").display()))
            .args(["-l", "mpv"])
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "{}",
            String::from_utf8_lossy(&build.stderr)
        );
        let path = format!(
            "{};{}",
            dir.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let run = Command::new(&exe).env("PATH", path).output().unwrap();
        assert!(run.status.success(), "probe.exe failed: {:?}", run.status);
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "2");
        std::fs::remove_dir_all(tmp).unwrap();
    }
}
