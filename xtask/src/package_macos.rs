//! `AnyPlay.app` for Apple Silicon: the program, libmpv and the shared FFmpeg libraries, and the
//! two FFmpeg tools, ad-hoc signed.
//!
//! Layout (one rpath each, no absolute paths):
//! - `Contents/MacOS/anyplay`, rpath `@executable_path/../Frameworks`
//! - `Contents/Frameworks/*.dylib`, rpath `@loader_path`
//! - `Contents/MacOS/{ffprobe,ffmpeg}`, rpath `@executable_path/../Frameworks`. They sit next to
//!   the program because that is where `anyplay-probe` looks first; a `Helpers` folder would need a
//!   change there.
//! - `Contents/Resources`: icon, license texts, `SOURCES.txt`, and `docs/` for HELP

use crate::docs;
use crate::package::{
    dir_size, open_with_extensions, run_checked, run_output, size_verdict, summary, target_dir,
    version, workspace_root, write_notices,
};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

const PLATFORM: &str = "macos-arm64";
const FRAMEWORKS_RPATH: &str = "@executable_path/../Frameworks";
const HELPERS: [&str; 2] = ["ffprobe", "ffmpeg"];
/// The app starts without the AJA library and only says that there is no driver, so nothing else
/// finds deps that are older than it. The photo libraries are checked by the build.
const REQUIRED_DEPS: [&str; 4] = [
    "bin/ffprobe",
    "bin/ffmpeg",
    "lib/libmpv.2.dylib",
    "lib/libanyplay_aja.dylib",
];

pub struct Built {
    pub app: PathBuf,
    pub zip: PathBuf,
}

pub fn run(_args: &[String]) -> Result<(), String> {
    if std::env::consts::ARCH != "aarch64" {
        return Err("the macOS package is built on Apple Silicon".into());
    }
    let built = build()?;
    let app_bytes = dir_size(&built.app)?;
    let zip_bytes = std::fs::metadata(&built.zip)
        .map_err(|e| e.to_string())?
        .len();
    let app_line = size_verdict("AnyPlay.app", app_bytes);
    let zip_line = format!("{}: {:.1} MB", built.zip.display(), zip_bytes as f64 / 1e6);
    summary(&format!(
        "### macOS package\n\n- {}\n- {zip_line}\n",
        app_line.as_ref().unwrap_or_else(|e| e)
    ));
    println!("{}\n{zip_line}", app_line?);
    Ok(())
}

pub fn build() -> Result<Built, String> {
    let version = version()?;
    let deps = target_dir().join("deps").join(PLATFORM);
    check_deps(&deps)?;
    let exe = build_release(&deps)?;

    let out_dir = target_dir().join("package").join("macos");
    let app = out_dir.join("AnyPlay.app");
    if out_dir.exists() {
        std::fs::remove_dir_all(&out_dir).map_err(|e| e.to_string())?;
    }
    let contents = app.join("Contents");
    let dirs = ["MacOS", "Frameworks", "Resources"].map(|d| contents.join(d));
    for d in &dirs {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let [macos, frameworks, resources] = dirs;
    let helpers = macos.clone();

    copy(&exe, &macos.join("anyplay"))?;
    set_rpaths(&macos.join("anyplay"), &[FRAMEWORKS_RPATH])?;
    for name in HELPERS {
        copy(&deps.join("bin").join(name), &helpers.join(name))?;
        set_rpaths(&helpers.join(name), &[FRAMEWORKS_RPATH])?;
    }
    for lib in frameworks_from(&deps.join("lib"))? {
        copy(&lib.0, &frameworks.join(&lib.1))?;
        set_rpaths(&frameworks.join(&lib.1), &["@loader_path"])?;
    }

    let plist = std::fs::read_to_string(workspace_root().join("packaging/macos/Info.plist"))
        .map_err(|e| format!("cannot read packaging/macos/Info.plist: {e}"))?;
    let plist = render_plist(&plist, &version, &open_with_extensions()?)?;
    std::fs::write(contents.join("Info.plist"), plist).map_err(|e| e.to_string())?;
    copy(
        &workspace_root().join("packaging/macos/AnyPlay.icns"),
        &resources.join("AnyPlay.icns"),
    )?;
    write_notices(&resources, PLATFORM)?;
    docs::copy(&docs::build()?, &resources.join(docs::FOLDER))?;

    // Inside out: libraries, tools, then the program and the bundle.
    let mut inner: Vec<PathBuf> = list(&frameworks)?;
    inner.extend(HELPERS.iter().map(|n| helpers.join(n)));
    for f in &inner {
        sign(f)?;
    }
    sign(&app)?;
    run_checked(
        Command::new("codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&app),
    )?;
    audit_links(&app).map_err(|e| e.join("\n"))?;

    let zip = out_dir.join(format!("AnyPlay-{version}-macos-arm64.zip"));
    // ditto keeps the signature and the file modes; zip(1) would drop extended attributes.
    run_checked(
        Command::new("ditto")
            .args(["-c", "-k", "--keepParent"])
            .arg(&app)
            .arg(&zip),
    )?;
    Ok(Built { app, zip })
}

fn check_deps(deps: &Path) -> Result<(), String> {
    match REQUIRED_DEPS.iter().find(|f| !deps.join(f).is_file()) {
        None => Ok(()),
        Some(f) => Err(format!(
            "{} is missing: run `cargo xtask deps` first",
            deps.join(f).display()
        )),
    }
}

/// The pinned libmpv, never Homebrew's. A package without libmpv or photos must not build.
fn build_env(deps: &Path) -> [(&'static str, OsString); 3] {
    [
        ("MPV_LIB_DIR", deps.join("lib").into()),
        ("ANYPLAY_REQUIRE_MPV", "1".into()),
        ("ANYPLAY_REQUIRE_PHOTO", "1".into()),
    ]
}

fn build_release(deps: &Path) -> Result<PathBuf, String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    run_checked(
        Command::new(cargo)
            .args(["build", "--release", "-p", "anyplay"])
            .envs(build_env(deps))
            .current_dir(workspace_root()),
    )?;
    let exe = target_dir().join("release/anyplay");
    if exe.is_file() {
        Ok(exe)
    } else {
        Err(format!("{} was not built", exe.display()))
    }
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| format!("cannot copy {}: {e}", from.display()))
}

fn list(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    v.sort();
    Ok(v)
}

/// The libraries to ship, as (file, name in Frameworks). Each real file goes in once, under the
/// name that other files link to (its install name), so the bundle holds no symlinks.
fn frameworks_from(lib_dir: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    let mut out = Vec::new();
    for path in list(lib_dir)? {
        let is_dylib = path.extension().is_some_and(|e| e == "dylib");
        if !is_dylib
            || std::fs::symlink_metadata(&path)
                .map_err(|e| e.to_string())?
                .is_symlink()
        {
            continue;
        }
        let id = run_output(Command::new("otool").arg("-D").arg(&path))?;
        let name =
            install_name(&id).ok_or_else(|| format!("{} has no install name", path.display()))?;
        out.push((path, name));
    }
    Ok(out)
}

/// File name of the install name in `otool -D` output (a header line, then the name).
fn install_name(otool_d: &str) -> Option<String> {
    let id = otool_d.lines().nth(1)?.trim();
    id.rsplit('/')
        .next()
        .filter(|n| !n.is_empty())
        .map(str::to_string)
}

/// Dependencies in `otool -L` output, without the file's own header line.
fn parse_links(otool_l: &str) -> Vec<String> {
    otool_l
        .lines()
        .skip(1)
        .filter_map(|l| {
            let l = l.trim();
            l.split(" (compatibility")
                .next()
                .filter(|s| !s.is_empty() && l.contains("(compat"))
        })
        .map(str::to_string)
        .collect()
}

/// `LC_RPATH` entries in `otool -l` output.
fn parse_rpaths(otool_l: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_rpath = false;
    for line in otool_l.lines() {
        let line = line.trim();
        if let Some(cmd) = line.strip_prefix("cmd ") {
            in_rpath = cmd == "LC_RPATH";
        } else if in_rpath && let Some(p) = line.strip_prefix("path ") {
            out.push(p.split(" (offset").next().unwrap_or(p).to_string());
            in_rpath = false;
        }
    }
    out
}

/// Links that a bundle may have: its own files by rpath or relative path, and the system.
fn link_allowed(dep: &str) -> bool {
    [
        "@rpath/",
        "@executable_path/",
        "@loader_path/",
        "/System/",
        "/usr/lib/",
    ]
    .iter()
    .any(|p| dep.starts_with(p))
}

/// Runs a tool whose chatter is noise (one warning per signature it invalidates); a failure
/// still carries its stderr.
fn quiet(cmd: &mut Command) -> Result<(), String> {
    run_output(cmd).map(|_| ())
}

/// Makes the file's rpaths exactly `keep`. Absolute rpaths from the build (the checkout's
/// `target/deps`, Homebrew) would let a dev machine run the bundle from outside it.
fn set_rpaths(file: &Path, keep: &[&str]) -> Result<(), String> {
    let have = parse_rpaths(&run_output(Command::new("otool").arg("-l").arg(file))?);
    for r in have.iter().filter(|r| !keep.contains(&r.as_str())) {
        quiet(
            Command::new("install_name_tool")
                .args(["-delete_rpath", r])
                .arg(file),
        )?;
    }
    for r in keep.iter().filter(|r| !have.iter().any(|h| h == **r)) {
        quiet(
            Command::new("install_name_tool")
                .args(["-add_rpath", r])
                .arg(file),
        )?;
    }
    Ok(())
}

/// install_name_tool and the linker leave a stale signature, and arm64 refuses to run one.
fn sign(path: &Path) -> Result<(), String> {
    quiet(
        Command::new("codesign")
            .args(["--force", "--sign", "-"])
            .arg(path),
    )
}

fn is_macho(path: &Path) -> bool {
    use std::io::Read;
    let mut magic = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_ok()
        && matches!(
            magic,
            [0xcf, 0xfa, 0xed, 0xfe] | [0xce, 0xfa, 0xed, 0xfe] | [0xca, 0xfe, 0xba, 0xbe]
        )
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    for p in list(dir)? {
        let kind = std::fs::symlink_metadata(&p)
            .map_err(|e| e.to_string())?
            .file_type();
        if kind.is_dir() {
            walk(&p, out)?;
        } else if kind.is_file() {
            out.push(p);
        }
    }
    Ok(())
}

/// Every Mach-O in the bundle: links only to the bundle or the system, `@rpath` names that exist
/// in `Contents/Frameworks`, and no absolute rpath. Returns the problems.
pub fn audit_links(app: &Path) -> Result<(), Vec<String>> {
    let frameworks = app.join("Contents/Frameworks");
    let mut files = Vec::new();
    walk(app, &mut files).map_err(|e| vec![e])?;
    let mut problems = Vec::new();
    let mut seen = 0;
    for f in files.iter().filter(|f| is_macho(f)) {
        seen += 1;
        let shown = f.strip_prefix(app).unwrap_or(f).display().to_string();
        let links = run_output(Command::new("otool").arg("-L").arg(f));
        let rpaths = run_output(Command::new("otool").arg("-l").arg(f));
        let (Ok(links), Ok(rpaths)) = (links, rpaths) else {
            problems.push(format!("{shown}: otool failed"));
            continue;
        };
        for dep in parse_links(&links) {
            if !link_allowed(&dep) {
                problems.push(format!("{shown}: links outside the bundle: {dep}"));
            } else if let Some(name) = dep.strip_prefix("@rpath/")
                && !frameworks.join(name).is_file()
            {
                problems.push(format!("{shown}: {dep} is not in Contents/Frameworks"));
            }
        }
        for r in parse_rpaths(&rpaths) {
            if !r.starts_with('@') {
                problems.push(format!("{shown}: absolute rpath {r}"));
            }
        }
    }
    if seen == 0 {
        problems.push("no Mach-O file found in the bundle".into());
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

const OPEN_WITH_MARK: &str = "<!-- @OPEN_WITH_EXTENSIONS@ -->";

/// The template with the version and one `<string>` for each Open With extension, at the
/// indent of the mark.
fn render_plist(template: &str, version: &str, extensions: &[String]) -> Result<String, String> {
    let line = template
        .lines()
        .find(|l| l.trim() == OPEN_WITH_MARK)
        .ok_or("Info.plist has no Open With mark")?;
    let indent = &line[..line.len() - line.trim_start().len()];
    let strings: Vec<String> = extensions
        .iter()
        .map(|e| format!("{indent}<string>{e}</string>"))
        .collect();
    Ok(template
        .replace(line, &strings.join("\n"))
        .replace("@VERSION@", version))
}

/// Each bitmap in an .icns as (type, side, RGBA). Non-bitmap entries (`info`, `TOC `) are left
/// out. `ic04` and `ic05` are ARGB planes packed with the icns run-length code.
#[cfg(test)]
pub(crate) fn icns_images(bytes: &[u8]) -> Result<Vec<(String, u32, Vec<u8>)>, String> {
    if bytes.get(..4) != Some(b"icns") {
        return Err("not an icns file".into());
    }
    let mut out = Vec::new();
    let mut at = 8;
    while at < bytes.len() {
        let head = bytes.get(at..at + 8).ok_or("truncated entry header")?;
        let kind = String::from_utf8_lossy(&head[..4]).into_owned();
        let len = u32::from_be_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let body = bytes
            .get(at + 8..at + len.max(8))
            .ok_or_else(|| format!("{kind}: entry runs past the end"))?;
        if body.starts_with(b"\x89PNG") {
            let (w, h, rgba) = crate::package_windows::decode_png(body)?;
            if w != h {
                return Err(format!("{kind}: {w}x{h} is not square"));
            }
            out.push((kind, w, rgba));
        } else if let Some(side) = match kind.as_str() {
            "ic04" => Some(16),
            "ic05" => Some(32),
            _ => None,
        } {
            let planes = body
                .strip_prefix(b"ARGB")
                .ok_or("ARGB entry without magic")?;
            out.push((kind, side, unpack_argb(planes, side)?));
        }
        at += len.max(8);
    }
    Ok(out)
}

/// Four planes (A, R, G, B) of `side` squared bytes. A byte below 0x80 copies the next n+1
/// bytes; a byte from 0x80 repeats the next byte n-0x80+3 times.
#[cfg(test)]
fn unpack_argb(mut data: &[u8], side: u32) -> Result<Vec<u8>, String> {
    let n = (side * side) as usize;
    let mut planes = Vec::with_capacity(4 * n);
    for _ in 0..4 {
        let start = planes.len();
        while planes.len() - start < n {
            let (&op, rest) = data.split_first().ok_or("ARGB data ends early")?;
            if op < 0x80 {
                let run = rest
                    .get(..op as usize + 1)
                    .ok_or("ARGB literal runs past the end")?;
                planes.extend_from_slice(run);
                data = &rest[op as usize + 1..];
            } else {
                let &v = rest.first().ok_or("ARGB repeat without a value")?;
                planes.extend(std::iter::repeat_n(v, op as usize - 0x80 + 3));
                data = &rest[1..];
            }
        }
        if planes.len() - start != n {
            return Err("ARGB run crosses a plane".into());
        }
    }
    let mut rgba = vec![0; 4 * n];
    for i in 0..n {
        rgba[4 * i..4 * i + 4].copy_from_slice(&[
            planes[n + i],
            planes[2 * n + i],
            planes[3 * n + i],
            planes[i],
        ]);
    }
    Ok(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argb_planes_unpack_literals_and_repeats() {
        // 2x2: A = 4 x 255 by repeat, R = literal 1 2 3 4, G = 4 x 0, B = literal then repeat.
        let data = [0x81, 255, 3, 1, 2, 3, 4, 0x81, 0, 0, 9, 0x80, 7];
        assert_eq!(
            unpack_argb(&data, 2).unwrap(),
            [1, 0, 9, 255, 2, 0, 7, 255, 3, 0, 7, 255, 4, 0, 7, 255]
        );
        assert!(unpack_argb(&data[..6], 2).is_err());
        // A repeat of 5 into a plane of 4 crosses into the next plane.
        assert!(unpack_argb(&[0x82, 1], 2).is_err());
    }

    #[test]
    fn old_deps_cannot_make_a_package_without_photos_or_aja() {
        let env = build_env(Path::new("deps"));
        for name in ["ANYPLAY_REQUIRE_MPV", "ANYPLAY_REQUIRE_PHOTO"] {
            assert!(env.contains(&(name, "1".into())), "{env:?}");
        }
        let deps = std::env::temp_dir().join(format!("anyplay-old-deps-{}", std::process::id()));
        for d in ["bin", "lib"] {
            std::fs::create_dir_all(deps.join(d)).unwrap();
        }
        for f in ["bin/ffprobe", "bin/ffmpeg", "lib/libmpv.2.dylib"] {
            std::fs::write(deps.join(f), "").unwrap();
        }
        let old = check_deps(&deps);
        std::fs::write(deps.join("lib/libanyplay_aja.dylib"), "").unwrap();
        let new = check_deps(&deps);
        std::fs::remove_dir_all(&deps).unwrap();
        assert!(old.unwrap_err().contains("libanyplay_aja.dylib"));
        assert_eq!(new, Ok(()));
    }

    #[test]
    fn icns_reader_refuses_other_files() {
        assert!(icns_images(b"\x89PNG....").is_err());
        assert!(icns_images(b"icns\0\0\0\x10ic10\0\0\x01\0").is_err());
    }

    const OTOOL_L: &str = "target/release/anyplay:\n\t/usr/lib/libobjc.A.dylib (compatibility version 1.0.0, current version 228.0.0)\n\t@rpath/libmpv.2.dylib (compatibility version 2.0.0, current version 2.0.0)\n";
    const OTOOL_RPATH: &str = "Load command 20\n          cmd LC_RPATH\n      cmdsize 40\n         path @executable_path/../lib (offset 12)\nLoad command 21\n          cmd LC_FUNCTION_STARTS\n      cmdsize 16\n         path nonsense\nLoad command 22\n          cmd LC_RPATH\n      cmdsize 72\n         path /Library/Developer/CommandLineTools/usr/lib/swift/macosx (offset 12)\n";

    #[test]
    fn links_are_read_without_the_header_line() {
        assert_eq!(
            parse_links(OTOOL_L),
            ["/usr/lib/libobjc.A.dylib", "@rpath/libmpv.2.dylib"]
        );
    }

    #[test]
    fn rpaths_are_read_only_from_rpath_commands() {
        assert_eq!(
            parse_rpaths(OTOOL_RPATH),
            [
                "@executable_path/../lib",
                "/Library/Developer/CommandLineTools/usr/lib/swift/macosx"
            ]
        );
    }

    #[test]
    fn install_name_is_the_file_name_of_the_id() {
        assert_eq!(
            install_name("lib/libmpv.2.dylib:\n@rpath/libmpv.2.dylib\n").as_deref(),
            Some("libmpv.2.dylib")
        );
        assert_eq!(install_name("only a header\n"), None);
    }

    #[test]
    fn link_allowed_accepts_bundle_and_system_and_refuses_homebrew() {
        for ok in [
            "@rpath/libmpv.2.dylib",
            "@loader_path/x.dylib",
            "@executable_path/../Frameworks/x.dylib",
            "/usr/lib/libSystem.B.dylib",
            "/System/Library/Frameworks/AppKit.framework/Versions/C/AppKit",
        ] {
            assert!(link_allowed(ok), "{ok}");
        }
        for bad in [
            "/opt/homebrew/opt/mpv/lib/libmpv.2.dylib",
            "/usr/local/lib/libfoo.dylib",
            "/Users/seth/Desktop/anyplay/target/deps/macos-arm64/lib/libmpv.2.dylib",
            "/Library/Frameworks/X.framework/X",
        ] {
            assert!(!link_allowed(bad), "{bad}");
        }
    }

    #[test]
    fn plist_gets_the_workspace_version() {
        let template = "<s>@VERSION@</s><t>@VERSION@</t>\n  <!-- @OPEN_WITH_EXTENSIONS@ -->\n";
        assert_eq!(
            render_plist(template, "1.2.3", &["mov".into()]).unwrap(),
            "<s>1.2.3</s><t>1.2.3</t>\n  <string>mov</string>\n"
        );
        assert!(render_plist("<s/>", "1.2.3", &[]).is_err());
    }

    /// The document types of the rendered Info.plist, as (rank, role, extensions) per entry.
    fn document_types(plist: &str) -> Vec<(String, String, Vec<String>)> {
        let body = plist
            .split("<key>CFBundleDocumentTypes</key>")
            .nth(1)
            .expect("no CFBundleDocumentTypes");
        let after = |s: &str, key: &str| -> String {
            let at = s.find(&format!("<key>{key}</key>")).unwrap();
            let rest = &s[at..];
            let open = rest.find("<string>").unwrap() + "<string>".len();
            rest[open..open + rest[open..].find("</string>").unwrap()].to_string()
        };
        let array_end = body
            .find("\n\t</array>")
            .expect("end of the document types");
        body[..array_end]
            .split("<dict>")
            .skip(1)
            .map(|d| {
                let exts_at = d.find("<key>CFBundleTypeExtensions</key>").unwrap();
                let exts = d[exts_at..]
                    .split("<string>")
                    .skip(1)
                    .map(|s| s[..s.find("</string>").unwrap()].to_string())
                    .collect();
                (
                    after(d, "LSHandlerRank"),
                    after(d, "CFBundleTypeRole"),
                    exts,
                )
            })
            .collect()
    }

    #[test]
    fn plist_lists_open_with_types_as_alternate() {
        let template =
            std::fs::read_to_string(workspace_root().join("packaging/macos/Info.plist")).unwrap();
        let exts = open_with_extensions().unwrap();
        let plist = render_plist(&template, "1.2.3", &exts).unwrap();
        let types = document_types(&plist);
        assert!(!types.is_empty());
        let mut listed = Vec::new();
        for (rank, role, e) in types {
            assert_eq!(rank, "Alternate", "never the default app");
            assert_eq!(role, "Viewer");
            listed.extend(e);
        }
        assert_eq!(listed, exts, "every extension of packaging/open-with.txt");
        for e in [
            "mov", "mp4", "mxf", "mkv", "wav", "mpg", "ts", "dng", "heic",
        ] {
            assert!(listed.iter().any(|l| l == e), "{e}");
        }
        // A declared UTI or a content-type list would claim the type or hide the extensions.
        for key in [
            "UTExportedTypeDeclarations",
            "UTImportedTypeDeclarations",
            "LSItemContentTypes",
        ] {
            assert!(!plist.contains(&format!("<key>{key}")), "{key}");
        }
        assert!(!plist.contains("@OPEN_WITH"), "the mark is replaced");
    }

    #[test]
    fn is_macho_reads_the_magic_number() {
        let dir = std::env::temp_dir().join(format!("anyplay-macho-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("m"), [0xcf, 0xfa, 0xed, 0xfe, 0]).unwrap();
        std::fs::write(dir.join("t"), b"text").unwrap();
        std::fs::write(dir.join("short"), [0xcf]).unwrap();
        assert!(is_macho(&dir.join("m")));
        assert!(!is_macho(&dir.join("t")));
        assert!(!is_macho(&dir.join("short")));
        assert!(!is_macho(&dir.join("missing")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // The bundle tests build the real package once per test run. They need the macOS deps in
    // target/deps/macos-arm64 and test media from `cargo xtask gen-media`.
    #[cfg(target_os = "macos")]
    mod bundle {
        use super::*;
        use crate::package::{no_window, report_skip, run_bounded};
        use std::sync::OnceLock;
        use std::time::Duration;

        fn bundle() -> &'static Built {
            static BUILT: OnceLock<Result<Built, String>> = OnceLock::new();
            BUILT
                .get_or_init(build)
                .as_ref()
                .unwrap_or_else(|e| panic!("cannot build the bundle: {e}"))
        }

        fn media() -> PathBuf {
            let p = target_dir().join("test-media/h264_709.mp4");
            assert!(
                p.is_file(),
                "run `cargo xtask gen-media`: {} is missing",
                p.display()
            );
            p
        }

        #[test]
        #[ignore = "long"]
        fn bundle_layout() {
            let c = bundle().app.join("Contents");
            for f in [
                "MacOS/anyplay",
                "Frameworks/libmpv.2.dylib",
                "Frameworks/libavcodec.63.dylib",
                "Frameworks/libavformat.63.dylib",
                "Frameworks/libavutil.61.dylib",
                "Frameworks/libavfilter.12.dylib",
                "Frameworks/libavdevice.63.dylib",
                "Frameworks/libswscale.10.dylib",
                "Frameworks/libswresample.7.dylib",
                "MacOS/ffprobe",
                "MacOS/ffmpeg",
                "Info.plist",
                "Resources/AnyPlay.icns",
                "Resources/OFL.txt",
                "Resources/OFL-Mono.txt",
                "Resources/OFL-Unifont.txt",
                "Resources/MIT-AnyPlay.txt",
                "Resources/GPL-3.0.txt",
                "Resources/LGPL-2.1.txt",
                "Resources/LGPL-3.0.txt",
                "Resources/THIRD-PARTY-NOTICES.txt",
                "Resources/SOURCES.txt",
            ] {
                assert!(c.join(f).is_file(), "missing Contents/{f}");
            }
            assert_eq!(crate::docs::check(&c.join("Resources/docs")), Ok(()));
            // One copy of FFmpeg and no symlinks that a zip could break.
            let mut all = Vec::new();
            walk(&bundle().app, &mut all).unwrap();
            let links: Vec<_> = list(&c.join("Frameworks"))
                .unwrap()
                .into_iter()
                .filter(|p| std::fs::symlink_metadata(p).unwrap().is_symlink())
                .collect();
            assert!(links.is_empty(), "{links:?}");
            let avcodec: Vec<_> = all
                .iter()
                .filter(|p| {
                    p.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("libavcodec")
                })
                .collect();
            assert_eq!(avcodec.len(), 1, "{avcodec:?}");
        }

        #[test]
        #[ignore = "long"]
        fn bundle_plist_keys() {
            let path = bundle().app.join("Contents/Info.plist");
            let read = |key: &str| {
                run_output(
                    Command::new("/usr/libexec/PlistBuddy")
                        .args(["-c", &format!("Print :{key}")])
                        .arg(&path),
                )
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|e| panic!("{key}: {e}"))
            };
            assert!(read("NSCameraUsageDescription").len() > 10);
            assert!(read("NSMicrophoneUsageDescription").len() > 10);
            assert_eq!(read("CFBundleIdentifier"), "com.meyerpro.anyplay");
            assert_eq!(read("LSMinimumSystemVersion"), "13.0");
            assert_eq!(read("NSHighResolutionCapable"), "true");
            assert_eq!(read("CFBundleExecutable"), "anyplay");
            assert_eq!(read("CFBundleShortVersionString"), version().unwrap());
            assert_eq!(read("CFBundleDocumentTypes:0:LSHandlerRank"), "Alternate");
            assert_eq!(read("CFBundleDocumentTypes:0:CFBundleTypeRole"), "Viewer");
            let exts = read("CFBundleDocumentTypes:0:CFBundleTypeExtensions");
            for e in ["mov", "mxf", "dng"] {
                assert!(exts.lines().any(|l| l.trim() == e), "{e} in {exts}");
            }
            run_checked(Command::new("plutil").arg("-lint").arg(&path)).unwrap();
        }

        #[test]
        #[ignore = "long"]
        fn bundle_no_outside_links() {
            if let Err(problems) = audit_links(&bundle().app) {
                panic!("{}", problems.join("\n"));
            }
        }

        #[test]
        #[ignore = "long"]
        fn bundle_signature_valid() {
            let out = Command::new("codesign")
                .args(["--verify", "--deep", "--strict", "--verbose=2"])
                .arg(&bundle().app)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let info = run_output(
                Command::new("codesign")
                    .args(["-dv"])
                    .arg(&bundle().app)
                    .stderr(std::process::Stdio::inherit()),
            );
            // `-dv` writes to stderr; the exit status is what matters here.
            assert!(info.is_ok());
        }

        /// Copies the bundle with ditto, so the copy keeps its signature like an unzipped one.
        fn copy_elsewhere(tag: &str) -> PathBuf {
            let dir = std::env::temp_dir().join(format!("anyplay-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let to = dir.join("Moved AnyPlay.app");
            run_checked(Command::new("ditto").arg(&bundle().app).arg(&to)).unwrap();
            to
        }

        #[test]
        #[ignore = "long"]
        fn bundle_runs_from_other_path() {
            let app = copy_elsewhere("run");
            let exe = app.join("Contents/MacOS/anyplay");
            let out =
                run_bounded(Command::new(&exe).arg("--version"), Duration::from_secs(20)).unwrap();
            assert!(
                out.status.success(),
                "--version: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(
                String::from_utf8_lossy(&out.stdout).contains(&version().unwrap()),
                "{}",
                String::from_utf8_lossy(&out.stdout)
            );
            for tool in HELPERS {
                let out = run_bounded(
                    Command::new(app.join("Contents/MacOS").join(tool)).arg("-version"),
                    Duration::from_secs(20),
                )
                .unwrap();
                assert!(
                    out.status.success(),
                    "{tool}: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            let out = run_bounded(
                Command::new(&exe)
                    .arg("--exit-after-first-frame")
                    .arg(media()),
                Duration::from_secs(60),
            )
            .unwrap();
            let stderr = String::from_utf8_lossy(&out.stderr);
            if !out.status.success() && no_window(&stderr) {
                report_skip(
                    "bundle_runs_from_other_path",
                    "no GL context for the window",
                );
            } else {
                assert!(out.status.success(), "open: {stderr}");
            }
            // The open without a window: the bundled ffprobe reads the file through its dylibs.
            let out = run_bounded(
                Command::new(app.join("Contents/MacOS/ffprobe"))
                    .args(["-v", "error", "-show_format", "-i"])
                    .arg(media()),
                Duration::from_secs(30),
            )
            .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(String::from_utf8_lossy(&out.stdout).contains("format_name"));
            std::fs::remove_dir_all(app.parent().unwrap()).unwrap();
        }

        /// The dyld load list of a real run holds only the bundle and the system.
        #[test]
        #[ignore = "long"]
        fn bundle_loads_only_bundled_libs() {
            let app = copy_elsewhere("dyld");
            let out = run_bounded(
                Command::new(app.join("Contents/MacOS/anyplay"))
                    .arg("--exit-after-first-frame")
                    .arg(media())
                    .env("DYLD_PRINT_LIBRARIES", "1"),
                Duration::from_secs(60),
            )
            .unwrap();
            let log = String::from_utf8_lossy(&out.stderr).into_owned();
            // Without a GL context the window step fails after the libraries have loaded, and
            // the load list below is still the one to check.
            if !out.status.success() && no_window(&log) {
                report_skip(
                    "bundle_loads_only_bundled_libs",
                    "no GL context for the window",
                );
            } else {
                assert!(out.status.success(), "{log}");
            }
            let loaded: Vec<&str> = log
                .lines()
                .filter_map(|l| l.split("dyld[").nth(1))
                // Lines read `dyld[pid]: <UUID> /path`; the other lines name no path.
                .filter_map(|l| l.split_once("]: <").and_then(|(_, r)| r.split_once("> ")))
                .map(|(_, path)| path.trim())
                .filter(|r| r.starts_with('/'))
                .collect();
            let bundle = app.canonicalize().unwrap();
            assert!(
                loaded.iter().any(|l| l.contains("libmpv.2.dylib")),
                "no libmpv in the dyld log ({} lines):\n{log}",
                loaded.len()
            );
            for l in &loaded {
                assert!(
                    l.starts_with(bundle.to_str().unwrap())
                        || l.starts_with("/System/")
                        || l.starts_with("/usr/lib/")
                        || l.starts_with("/Library/Apple/")
                        || l.starts_with("/private/preboot/"),
                    "loaded from outside the bundle: {l}"
                );
            }
            std::fs::remove_dir_all(app.parent().unwrap()).unwrap();
        }

        #[test]
        #[ignore = "long"]
        fn bundle_size() {
            let line = size_verdict("AnyPlay.app", dir_size(&bundle().app).unwrap()).unwrap();
            println!("{line}");
        }

        #[test]
        #[ignore = "long"]
        fn bundle_zip() {
            let b = bundle();
            assert_eq!(
                b.zip.file_name().unwrap().to_string_lossy(),
                format!("AnyPlay-{}-macos-arm64.zip", version().unwrap())
            );
            // The signature has to survive the zip.
            let dir = std::env::temp_dir().join(format!("anyplay-unzip-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            run_checked(
                Command::new("ditto")
                    .args(["-x", "-k"])
                    .arg(&b.zip)
                    .arg(&dir),
            )
            .unwrap();
            run_checked(
                Command::new("codesign")
                    .args(["--verify", "--deep", "--strict"])
                    .arg(dir.join("AnyPlay.app")),
            )
            .unwrap();
            let zip_bytes = std::fs::metadata(&b.zip).unwrap().len();
            println!("zip {:.1} MB", zip_bytes as f64 / 1e6);
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}
