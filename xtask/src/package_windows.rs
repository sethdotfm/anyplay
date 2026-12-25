//! The Windows zip of SPEC 13: one folder with `AnyPlay.exe`, `runtime\` (`libmpv-2.dll`, the
//! FFmpeg DLLs, `ffprobe.exe`, `ffmpeg.exe`), `licenses\` and `docs\`. The program links the MSVC target,
//! and the DLLs come from the mingw cross build in `target/deps/windows-x64`.
//!
//! The exe delay-loads libmpv, so Windows does not look for it at start; `main` adds
//! `runtime\` to the DLL search first. The tools sit beside their DLLs and need nothing extra.
//!
//! The icon, the manifest (DPI awareness) and the windows subsystem go in at link time from
//! here, so `crates/app` stays free of Windows build code and dev builds keep their console.
//! The CRT is linked statically: Windows has no vcruntime140.dll of its own.
//!
//! Beside the zip, WiX v5 builds an MSI of the same folder from `packaging/windows/anyplay.wxs`
//! and a `files.wxs` generated here, so the MSI can never ship a file that the zip lacks. An
//! `openwith.wxs`, also generated, registers the Open With entries of ADR 0014.

use crate::deps::pe;
use crate::docs;
use crate::package::{
    BUILD_ARGS, dir_size, open_with_extensions, run_checked, run_output, size_verdict, summary,
    target_dir, version, workspace_root, write_notices,
};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

const PLATFORM: &str = "windows-x64";
const TARGET: &str = "x86_64-pc-windows-msvc";
const TOOLS: [&str; 2] = ["ffprobe.exe", "ffmpeg.exe"];
const EXE_NAME: &str = "AnyPlay.exe";
const RUNTIME: &str = "runtime";
const LICENSES: &str = "licenses";
const LIBMPV: &str = "libmpv-2.dll";
/// The deps DLLs that the exe links, as (import library base name, DLL). Each lives in
/// `runtime\`, so each is delay-loaded: Windows must not look for it before `main` runs.
const DELAY_LOADED: &[(&str, &str)] = &[
    ("mpv", LIBMPV),
    ("raw_r", "libraw_r.dll"),
    ("heif", "libheif.dll"),
    ("srt", "libsrt.dll"),
];
/// Set at compile time of the packaged exe: `main` then requires `runtime\`.
const PACKAGED_ENV: &str = "ANYPLAY_PACKAGED";
const SUBSYSTEM_WINDOWS: u16 = 2;
/// CI installs this WiX with `dotnet tool`; xtask refuses another major version.
const WIX_VERSION: &str = "5.0.2";

/// Windows ships these in System32 on every supported version. Names are lower case.
const SYSTEM_DLLS: &[&str] = &[
    "kernel32.dll",
    "kernelbase.dll",
    "ntdll.dll",
    "user32.dll",
    "gdi32.dll",
    "advapi32.dll",
    "shell32.dll",
    "ole32.dll",
    "oleaut32.dll",
    "ws2_32.dll",
    "bcrypt.dll",
    "msvcrt.dll",
    "ucrtbase.dll",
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
    "comctl32.dll",
    "shcore.dll",
    "uxtheme.dll",
    "rpcrt4.dll",
    "iphlpapi.dll",
    "dxva2.dll",
    "userenv.dll",
    "propsys.dll",
    "mf.dll",
    "mfplat.dll",
    "mfreadwrite.dll",
    "mmdevapi.dll",
    "ksuser.dll",
    "cfgmgr32.dll",
    "powrprof.dll",
    "wldap32.dll",
    "winspool.drv",
    "hid.dll",
    "shell32.dll",
];

/// C++ and C runtimes that a clean Windows does not have, even when a CI image does.
const NOT_SYSTEM_PREFIXES: &[&str] = &[
    "vcruntime",
    "msvcp",
    "vcomp",
    "concrt",
    "mfc",
    "libgcc",
    "libstdc++",
    "libwinpthread",
];

pub struct Built {
    pub folder: PathBuf,
    pub zip: PathBuf,
    pub msi: PathBuf,
}

pub fn folder_name(version: &str) -> String {
    format!("AnyPlay-{version}-windows-x64")
}

pub fn run(_args: &[String]) -> Result<(), String> {
    let built = build()?;
    let bytes = dir_size(&built.folder)?;
    let zip_bytes = std::fs::metadata(&built.zip)
        .map_err(|e| e.to_string())?
        .len();
    let line = size_verdict(&folder_name(&version()?), bytes);
    let zip_line = format!("{}: {:.1} MB", built.zip.display(), zip_bytes as f64 / 1e6);
    let msi_bytes = std::fs::metadata(&built.msi)
        .map_err(|e| e.to_string())?
        .len();
    let msi_line = format!("{}: {:.1} MB", built.msi.display(), msi_bytes as f64 / 1e6);
    summary(&format!(
        "### Windows package\n\n- {}\n- {zip_line}\n- {msi_line}\n",
        line.as_ref().unwrap_or_else(|e| e)
    ));
    println!("{}\n{zip_line}\n{msi_line}", line?);
    Ok(())
}

pub fn build() -> Result<Built, String> {
    if !cfg!(windows) {
        return Err("the Windows exe links with MSVC and is built on Windows; \
            CI does it on windows-latest"
            .into());
    }
    let deps = deps_dir()?;
    let res = compile_resources()?;
    let msvc = msvc_import_lib(&deps)?;
    let exe = build_release(&res, &msvc)?;
    let bytes = std::fs::read(&exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    if pe::subsystem(&bytes) != Some(SUBSYSTEM_WINDOWS) {
        return Err(format!(
            "{} is not a windows-subsystem program",
            exe.display()
        ));
    }
    check_delay_load(&bytes)?;
    let (folder, zip) = stage_and_zip(&exe, &deps)?;
    let msi = zip.with_extension("msi");
    build_msi(&folder, &msi_version(&version()?)?, &msi)?;
    Ok(Built { folder, zip, msi })
}

fn deps_dir() -> Result<PathBuf, String> {
    let deps = target_dir().join("deps").join(PLATFORM);
    if deps.join("bin").is_dir() {
        Ok(deps)
    } else {
        Err(format!(
            "{} is missing: run `cargo xtask deps`, or unpack the deps workflow artifact there",
            deps.display()
        ))
    }
}

pub fn stage_and_zip(exe: &Path, deps: &Path) -> Result<(PathBuf, PathBuf), String> {
    let out = target_dir().join("package").join("windows");
    stage_and_zip_into(exe, deps, &docs::build()?, &out)
}

/// Stages the folder in `out_dir` and zips it. The host does not matter, so tests can run it
/// with a stand-in exe.
pub fn stage_and_zip_into(
    exe: &Path,
    deps: &Path,
    docs: &Path,
    out_dir: &Path,
) -> Result<(PathBuf, PathBuf), String> {
    let version = version()?;
    if out_dir.exists() {
        std::fs::remove_dir_all(out_dir).map_err(|e| e.to_string())?;
    }
    let folder = out_dir.join(folder_name(&version));
    stage(exe, deps, docs, &folder)?;
    let problems = layout_problems(&folder)?;
    if !problems.is_empty() {
        return Err(format!(
            "the package folder is wrong:\n{}",
            problems.join("\n")
        ));
    }
    let zip = out_dir.join(format!("{}.zip", folder_name(&version)));
    // bsdtar picks the zip format from the extension; Windows 10+ and macOS both ship it.
    run_checked(
        Command::new(bsdtar())
            .args(["-a", "-c", "-f"])
            .arg(&zip)
            .arg("-C")
            .arg(out_dir)
            .arg(folder_name(&version)),
    )?;
    Ok((folder, zip))
}

fn bsdtar() -> PathBuf {
    if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        return PathBuf::from(root).join("System32").join("tar.exe");
    }
    // macOS `tar` is bsdtar; on Linux GNU tar cannot write a zip, so take bsdtar when present.
    std::env::var_os("PATH")
        .and_then(|p| {
            std::env::split_paths(&p)
                .map(|d| d.join("bsdtar"))
                .find(|t| t.is_file())
        })
        .unwrap_or_else(|| PathBuf::from("tar"))
}

/// Every file under `folder` as a path relative to it with `/` separators, sorted.
pub fn package_files(folder: &Path) -> Result<Vec<String>, String> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<(), String> {
        for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_dir() {
                walk(&entry.path(), &format!("{prefix}{name}/"), out)?;
            } else if kind.is_file() {
                out.push(format!("{prefix}{name}"));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(folder, "", &mut out)?;
    out.sort();
    Ok(out)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `files.wxs`: one component for each file of the portable folder, in component group
/// `PackageFiles` under `APPLICATIONFOLDER`. Sources are relative, resolved by `wix build -b`.
/// The top-level exe gets the id `AnyPlayExe` that the shortcuts point at.
pub fn files_wxs(files: &[String]) -> Result<String, String> {
    let is_exe = |f: &str| f.eq_ignore_ascii_case(EXE_NAME);
    if !files.iter().any(|f| is_exe(f)) {
        return Err(format!("the package has no {EXE_NAME} at the top"));
    }
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <!-- Generated by cargo xtask package from the portable folder. -->\n\
         <Wix xmlns=\"http://wixtoolset.org/schemas/v4/wxs\">\n  <Fragment>\n    \
         <ComponentGroup Id=\"PackageFiles\" Directory=\"APPLICATIONFOLDER\">\n",
    );
    for file in files {
        let source = xml_escape(&file.replace('/', "\\"));
        let line = if is_exe(file) {
            format!(
                "<Component><File Id=\"AnyPlayExe\" Source=\"{source}\" KeyPath=\"yes\" /></Component>"
            )
        } else if let Some((dir, _)) = file.rsplit_once('/') {
            let dir = xml_escape(&dir.replace('/', "\\"));
            format!("<Component Subdirectory=\"{dir}\"><File Source=\"{source}\" /></Component>")
        } else {
            format!("<Component><File Source=\"{source}\" /></Component>")
        };
        out.push_str(&format!("      {line}\n"));
    }
    out.push_str("    </ComponentGroup>\n  </Fragment>\n</Wix>\n");
    Ok(out)
}

/// The ProgID that `.<ext>\OpenWithProgids` names. Never the default value of an extension key.
pub const OPEN_WITH_PROGID: &str = "AnyPlay.Media";

/// `openwith.wxs`: component group `OpenWith`, which offers AnyPlay under Open With for each
/// extension and sets no default handler (ADR 0014). HKMU follows the install scope, so a per-user
/// install writes HKCU only. Uninstall removes each value; the two keys that only AnyPlay uses go
/// whole, while `.<ext>\OpenWithProgids` is shared with other apps and keeps their entries.
pub fn open_with_wxs(extensions: &[String]) -> Result<String, String> {
    if extensions.is_empty() {
        return Err("no Open With extensions".into());
    }
    let open = "&quot;[#AnyPlayExe]&quot; &quot;%1&quot;";
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <!-- Generated by cargo xtask package from packaging/open-with.txt. -->\n\
         <Wix xmlns=\"http://wixtoolset.org/schemas/v4/wxs\">\n  <Fragment>\n    \
         <ComponentGroup Id=\"OpenWith\" Directory=\"APPLICATIONFOLDER\">\n      \
         <Component Id=\"OpenWith\" Guid=\"066E2693-D483-45BD-9BBD-46CF7429DE8C\">\n        \
         <RegistryKey Root=\"HKMU\" Key=\"Software\\Classes\\Applications\\{EXE_NAME}\" ForceDeleteOnUninstall=\"yes\">\n          \
         <RegistryValue Name=\"FriendlyAppName\" Type=\"string\" Value=\"AnyPlay\" KeyPath=\"yes\" />\n          \
         <RegistryValue Key=\"shell\\open\\command\" Type=\"string\" Value=\"{open}\" />\n"
    );
    for e in extensions {
        out.push_str(&format!(
            "          <RegistryValue Key=\"SupportedTypes\" Name=\".{}\" Type=\"string\" Value=\"\" />\n",
            xml_escape(e)
        ));
    }
    out.push_str(&format!(
        "        </RegistryKey>\n        \
         <RegistryKey Root=\"HKMU\" Key=\"Software\\Classes\\{OPEN_WITH_PROGID}\" ForceDeleteOnUninstall=\"yes\">\n          \
         <RegistryValue Type=\"string\" Value=\"AnyPlay media file\" />\n          \
         <RegistryValue Key=\"DefaultIcon\" Type=\"string\" Value=\"&quot;[#AnyPlayExe]&quot;,0\" />\n          \
         <RegistryValue Key=\"shell\\open\\command\" Type=\"string\" Value=\"{open}\" />\n        \
         </RegistryKey>\n"
    ));
    for e in extensions {
        out.push_str(&format!(
            "        <RegistryValue Root=\"HKMU\" Key=\"Software\\Classes\\.{}\\OpenWithProgids\" Name=\"{OPEN_WITH_PROGID}\" Type=\"string\" Value=\"\" />\n",
            xml_escape(e)
        ));
    }
    out.push_str("      </Component>\n    </ComponentGroup>\n  </Fragment>\n</Wix>\n");
    Ok(out)
}

/// The MSI ProductVersion: the numeric `major.minor.patch` of the crate version. Windows
/// Installer allows at most 255.255.65535 and compares only these three fields.
pub fn msi_version(version: &str) -> Result<String, String> {
    let core = version.split(['-', '+']).next().unwrap_or_default();
    let parts: Vec<u32> = core
        .split('.')
        .map(|p| p.parse::<u32>())
        .collect::<Result<_, _>>()
        .map_err(|_| format!("version {version:?} is not major.minor.patch"))?;
    match parts[..] {
        [a, b, c] if a <= 255 && b <= 255 && c <= 65535 => Ok(format!("{a}.{b}.{c}")),
        [_, _, _] => Err(format!("version {version:?} is above 255.255.65535")),
        _ => Err(format!("version {version:?} is not major.minor.patch")),
    }
}

/// Plain text as RTF for the license page of the WixUI dialogs.
pub fn license_rtf(text: &str) -> String {
    let mut out = String::from("{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Segoe UI;}}\\fs16\n");
    for (i, line) in text.lines().enumerate() {
        if i > 0 {
            out.push_str("\\par\n");
        }
        for ch in line.chars() {
            match ch {
                '\\' | '{' | '}' => {
                    out.push('\\');
                    out.push(ch);
                }
                c if c.is_ascii() => out.push(c),
                // \uN takes a signed 16-bit unit; `?` is the fallback for old readers.
                c => {
                    let mut buf = [0u16; 2];
                    for unit in c.encode_utf16(&mut buf) {
                        out.push_str(&format!("\\u{}?", *unit as i16));
                    }
                }
            }
        }
    }
    out.push('}');
    out
}

fn wix() -> Result<Command, String> {
    let out = run_output(Command::new("wix").arg("--version")).map_err(|e| {
        format!("{e}\nInstall WiX: dotnet tool install --global wix --version {WIX_VERSION}")
    })?;
    let major = WIX_VERSION.split('.').next().unwrap_or_default();
    if !out.trim().starts_with(&format!("{major}.")) {
        return Err(format!("wix {} is not WiX {major}", out.trim()));
    }
    Ok(Command::new("wix"))
}

/// Builds `msi` from the staged `folder` with the given ProductVersion.
pub fn build_msi(folder: &Path, msi_version: &str, msi: &Path) -> Result<PathBuf, String> {
    let work = target_dir().join("package").join("wix");
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let files = work.join("files.wxs");
    std::fs::write(&files, files_wxs(&package_files(folder)?)?).map_err(|e| e.to_string())?;
    let open_with = work.join("openwith.wxs");
    std::fs::write(&open_with, open_with_wxs(&open_with_extensions()?)?)
        .map_err(|e| e.to_string())?;
    let root = workspace_root();
    let gpl = std::fs::read_to_string(root.join("packaging/licenses/GPL-3.0.txt"))
        .map_err(|e| format!("GPL-3.0.txt: {e}"))?;
    let rtf = work.join("license.rtf");
    std::fs::write(&rtf, license_rtf(&gpl)).map_err(|e| e.to_string())?;
    let windows = root.join("packaging/windows");
    if let Some(dir) = msi.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    run_checked(
        wix()?
            .arg("build")
            .arg(windows.join("anyplay.wxs"))
            .arg(&files)
            .arg(&open_with)
            .args(["-arch", "x64", "-culture", "en-US"])
            .arg("-ext")
            .arg(format!("WixToolset.UI.wixext/{WIX_VERSION}"))
            .arg("-loc")
            .arg(windows.join("anyplay.wxl"))
            .arg("-d")
            .arg(format!("Version={msi_version}"))
            .arg("-d")
            .arg(format!("LicenseRtf={}", rtf.display()))
            .arg("-b")
            .arg(folder)
            .arg("-b")
            .arg(&windows)
            .arg("-o")
            .arg(msi),
    )?;
    Ok(msi.to_path_buf())
}

/// What to copy from `deps/<platform>/bin`, as file names. Every DLL goes in, so a library that
/// FFmpeg gains later cannot be left out; the tools and libmpv must be there.
pub fn files_from_deps(bin_names: &[String]) -> Result<Vec<String>, String> {
    let lower = |s: &String| s.to_ascii_lowercase();
    let mut out: Vec<String> = bin_names
        .iter()
        .filter(|n| lower(n).ends_with(".dll") || TOOLS.contains(&lower(n).as_str()))
        .cloned()
        .collect();
    out.sort();
    let mut missing = Vec::new();
    for want in ["libmpv-2.dll", "ffprobe.exe", "ffmpeg.exe"] {
        if !out.iter().any(|n| lower(n) == want) {
            missing.push(want.to_string());
        }
    }
    for prefix in [
        "avcodec-",
        "avformat-",
        "avutil-",
        "avfilter-",
        "swscale-",
        "swresample-",
    ] {
        if !out.iter().any(|n| lower(n).starts_with(prefix)) {
            missing.push(format!("{prefix}*.dll"));
        }
    }
    if missing.is_empty() {
        Ok(out)
    } else {
        Err(format!("deps bin is missing: {}", missing.join(", ")))
    }
}

fn stage(exe: &Path, deps: &Path, docs: &Path, folder: &Path) -> Result<(), String> {
    let runtime = folder.join(RUNTIME);
    let licenses = folder.join(LICENSES);
    for dir in [&runtime, &licenses] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let bin = deps.join("bin");
    let names: Vec<String> = std::fs::read_dir(&bin)
        .map_err(|e| format!("{}: {e}", bin.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    for name in files_from_deps(&names)? {
        std::fs::copy(bin.join(&name), runtime.join(&name))
            .map_err(|e| format!("cannot copy {name}: {e}"))?;
    }
    std::fs::copy(exe, folder.join(EXE_NAME))
        .map_err(|e| format!("cannot copy {}: {e}", exe.display()))?;
    docs::copy(docs, &folder.join(docs::FOLDER))?;
    write_notices(&licenses, PLATFORM)
}

fn is_pe(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".exe") || n.ends_with(".dll")
}

fn system_dll(name: &str) -> bool {
    if SYSTEM_DLLS.contains(&name)
        || name.starts_with("api-ms-win-")
        || name.starts_with("ext-ms-win-")
    {
        return true;
    }
    // On a Windows host the real System32 is the better list, minus the runtimes that a clean
    // install lacks.
    if cfg!(windows) && !NOT_SYSTEM_PREFIXES.iter().any(|p| name.starts_with(p)) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        return Path::new(&root).join("System32").join(name).is_file();
    }
    false
}

/// Imports of every exe and DLL in `folder` that are neither in the folder nor in Windows.
pub fn missing_imports(folder: &Path) -> Result<Vec<String>, String> {
    let mut files: Vec<String> = std::fs::read_dir(folder)
        .map_err(|e| format!("{}: {e}", folder.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_ascii_lowercase())
        .collect();
    files.sort();
    let mut missing = Vec::new();
    for file in files.iter().filter(|f| is_pe(f)) {
        let path = std::fs::read_dir(folder)
            .map_err(|e| e.to_string())?
            .filter_map(|e| e.ok())
            .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(file))
            .map(|e| e.path())
            .ok_or("file vanished")?;
        let data = std::fs::read(&path).map_err(|e| e.to_string())?;
        let mut imports = pe::imports(&data).ok_or_else(|| format!("{file} is not a PE file"))?;
        imports.extend(delay_imports(&data).ok_or_else(|| format!("{file}: bad delay table"))?);
        for imp in imports {
            let imp = imp.to_ascii_lowercase();
            if !files.contains(&imp) && !system_dll(&imp) {
                missing.push(format!("{file} imports {imp}"));
            }
        }
    }
    Ok(missing)
}

/// Faults of the staged or unzipped folder: anything at the root but the exe and the three
/// folders, an exe import that Windows cannot resolve before `runtime\\` is on the DLL search,
/// and an import of a `runtime\\` file that neither the folder nor Windows holds.
pub fn layout_problems(folder: &Path) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    let mut root: Vec<String> = std::fs::read_dir(folder)
        .map_err(|e| format!("{}: {e}", folder.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    root.sort();
    let want = [EXE_NAME, docs::FOLDER, LICENSES, RUNTIME];
    for name in root.iter().filter(|n| !want.contains(&n.as_str())) {
        problems.push(format!("not allowed at the folder root: {name}"));
    }
    for name in want.iter().filter(|w| !root.iter().any(|n| n == *w)) {
        problems.push(format!("missing at the folder root: {name}"));
    }
    let runtime = folder.join(RUNTIME);
    let shipped: Vec<String> = std::fs::read_dir(&runtime)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_ascii_lowercase())
        .collect();
    if let Ok(exe) = std::fs::read(folder.join(EXE_NAME)) {
        let at_start = pe::imports(&exe).ok_or(format!("{EXE_NAME} is not a PE file"))?;
        for imp in at_start.iter().map(|i| i.to_ascii_lowercase()) {
            if !system_dll(&imp) {
                problems.push(format!(
                    "{EXE_NAME} imports {imp} at start, before runtime\\ is on the DLL search"
                ));
            }
        }
        let delayed = delay_imports(&exe).ok_or(format!("{EXE_NAME}: bad delay table"))?;
        for imp in delayed.iter().map(|i| i.to_ascii_lowercase()) {
            if !shipped.contains(&imp) && !system_dll(&imp) {
                problems.push(format!(
                    "{EXE_NAME} delay-loads {imp}, which runtime\\ does not hold"
                ));
            }
        }
    }
    if runtime.is_dir() {
        problems.extend(missing_imports(&runtime)?);
    }
    Ok(problems)
}

/// libmpv and the other deps DLLs must be in the delay-load table: in the normal table Windows
/// would look for them before `main` runs, in the exe folder and on PATH only.
pub fn check_delay_load(exe: &[u8]) -> Result<(), String> {
    let normal = pe::imports(exe).ok_or("the exe is not a PE file")?;
    let delayed = delay_imports(exe).ok_or("the exe has a bad delay-load table")?;
    for (_, dll) in DELAY_LOADED {
        let is = |n: &String| n.eq_ignore_ascii_case(dll);
        if normal.iter().any(is) {
            return Err(format!("the exe imports {dll} at start"));
        }
        if !delayed.iter().any(is) {
            return Err(format!("the exe does not delay-load {dll}"));
        }
    }
    Ok(())
}

/// DLL names in the delay-load table (data directory 13). MSVC writes RVA-based descriptors
/// (attribute bit 0); the old VA form is refused rather than misread.
pub fn delay_imports(data: &[u8]) -> Option<Vec<String>> {
    let u16_at = |o: usize| -> Option<usize> {
        Some(u16::from_le_bytes(data.get(o..o + 2)?.try_into().ok()?) as usize)
    };
    let u32_at = |o: usize| -> Option<usize> {
        Some(u32::from_le_bytes(data.get(o..o + 4)?.try_into().ok()?) as usize)
    };
    if data.get(0..2)? != b"MZ" {
        return None;
    }
    let pe = u32_at(0x3c)?;
    if data.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let nsections = u16_at(pe + 6)?;
    let opt = pe + 24;
    let dirs = match u16_at(opt)? {
        0x20b => opt + 112,
        0x10b => opt + 96,
        _ => return None,
    };
    if u32_at(dirs - 4)? <= 13 {
        return Some(Vec::new());
    }
    let rva = u32_at(dirs + 13 * 8)?;
    if rva == 0 {
        return Some(Vec::new());
    }
    let table = opt + u16_at(pe + 20)?;
    let offset = |rva: usize| -> Option<usize> {
        (0..nsections).find_map(|i| {
            let s = table + i * 40;
            let (vs, va, rs, raw) = (
                u32_at(s + 8)?,
                u32_at(s + 12)?,
                u32_at(s + 16)?,
                u32_at(s + 20)?,
            );
            (rva >= va && rva < va + vs.max(rs)).then_some(raw + rva - va)
        })
    };
    let mut at = offset(rva)?;
    let mut names = Vec::new();
    loop {
        let name_rva = u32_at(at + 4)?;
        if name_rva == 0 {
            return Some(names);
        }
        if u32_at(at)? & 1 == 0 {
            return None;
        }
        let rest = data.get(offset(name_rva)?..)?;
        let end = rest.iter().position(|&b| b == 0)?;
        names.push(String::from_utf8_lossy(&rest[..end]).into_owned());
        at += 32;
    }
}

/// rc.exe from PATH, else the newest Windows SDK under Program Files (x86).
fn find_rc() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let rc = dir.join("rc.exe");
            if rc.is_file() {
                return Ok(rc);
            }
        }
    }
    let pf =
        std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| "C:\\Program Files (x86)".into());
    newest_sdk_rc(&Path::new(&pf).join("Windows Kits").join("10").join("bin"))
        .ok_or_else(|| "rc.exe not found: install the Windows SDK".into())
}

/// `<bin>/<version>/x64/rc.exe` with the highest version folder, compared by number parts.
fn newest_sdk_rc(bin: &Path) -> Option<PathBuf> {
    let key = |name: &str| -> Vec<u32> { name.split('.').filter_map(|p| p.parse().ok()).collect() };
    std::fs::read_dir(bin)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| {
            (
                key(&e.file_name().to_string_lossy()),
                e.path().join("x64").join("rc.exe"),
            )
        })
        .filter(|(k, rc)| !k.is_empty() && rc.is_file())
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, rc)| rc)
}

fn compile_resources() -> Result<PathBuf, String> {
    let dir = workspace_root().join("packaging/windows");
    let out = target_dir().join("package");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let res = out.join("anyplay.res");
    run_checked(
        Command::new(find_rc()?)
            .arg("/nologo")
            .arg("/fo")
            .arg(&res)
            .arg("anyplay.rc")
            // rc resolves the icon and manifest names against the working directory.
            .current_dir(&dir),
    )?;
    Ok(res)
}

/// Link arguments for the packaged exe. The entry point stays Rust's `main`: link.exe would
/// otherwise want WinMain for the windows subsystem.
fn rustflags(res: &Path) -> String {
    [
        "-Ctarget-feature=+crt-static".to_string(),
        "-Clink-arg=/SUBSYSTEM:WINDOWS".to_string(),
        "-Clink-arg=/ENTRY:mainCRTStartup".to_string(),
        format!("-Clink-arg={}", res.display()),
        "-Clink-arg=delayimp.lib".to_string(),
    ]
    .into_iter()
    // Windows looks for a normal import before `main`; a delay-load waits for first use.
    .chain(
        DELAY_LOADED
            .iter()
            .map(|(_, dll)| format!("-Clink-arg=/DELAYLOAD:{dll}")),
    )
    .collect::<Vec<_>>()
    .join("\x1f")
}

/// `msvc` holds `lib\` (the lib.exe import libraries: mpv, srt, raw_r, heif) and `include\`
/// (the deps headers).
fn build_env(msvc: &Path) -> Vec<(&'static str, OsString)> {
    vec![
        ("ANYPLAY_REQUIRE_MPV", "1".into()),
        ("ANYPLAY_REQUIRE_PHOTO", "1".into()),
        (PACKAGED_ENV, "windows".into()),
        ("MPV_LIB_DIR", msvc.join("lib").into()),
        ("LIBRAW_DIR", msvc.into()),
        ("LIBHEIF_DIR", msvc.into()),
    ]
}

/// link.exe ignores /DELAYLOAD for the dlltool import libraries in the deps (LNK4199): it only
/// delay-loads from the short import format that lib.exe writes. So rebuild each from its .def.
fn msvc_import_lib(deps: &Path) -> Result<PathBuf, String> {
    let dir = target_dir().join("package").join("deps-msvc");
    let lib = dir.join("lib");
    std::fs::create_dir_all(&lib).map_err(|e| e.to_string())?;
    let lib_exe = find_lib_exe()?;
    for (base, dll) in DELAY_LOADED {
        let def = deps.join("lib").join(format!("{base}.def"));
        if !def.is_file() {
            return Err(format!("{} is missing: rebuild the deps", def.display()));
        }
        let out = lib.join(format!("{base}.lib"));
        run_checked(Command::new(&lib_exe).args(import_lib_args(&def, &out, dll)))?;
    }
    copy_tree(&deps.join("include"), &dir.join("include"))?;
    Ok(dir)
}

/// The headers that the photo shim compiles against.
fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for e in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let p = e.map_err(|e| e.to_string())?.path();
        let dest = to.join(p.file_name().unwrap_or_default());
        if p.is_dir() {
            copy_tree(&p, &dest)?;
        } else {
            std::fs::copy(&p, &dest).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    Ok(())
}

fn import_lib_args(def: &Path, out: &Path, dll: &str) -> Vec<String> {
    vec![
        "/nologo".into(),
        "/machine:x64".into(),
        format!("/def:{}", def.display()),
        format!("/name:{dll}"),
        format!("/out:{}", out.display()),
    ]
}

/// lib.exe is not on PATH outside a developer prompt; vswhere ships with every VS install.
fn find_lib_exe() -> Result<PathBuf, String> {
    let pf =
        std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| "C:\\Program Files (x86)".into());
    let vswhere = Path::new(&pf)
        .join("Microsoft Visual Studio")
        .join("Installer")
        .join("vswhere.exe");
    let out = Command::new(&vswhere)
        .args([
            "-latest",
            "-products",
            "*",
            "-requires",
            "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
            "-find",
            "VC\\Tools\\MSVC\\**\\bin\\Hostx64\\x64\\lib.exe",
        ])
        .output()
        .map_err(|e| format!("{}: {e}", vswhere.display()))?;
    newest_msvc_tool(&String::from_utf8_lossy(&out.stdout))
        .ok_or_else(|| "lib.exe not found: install the MSVC build tools".into())
}

/// The path under `MSVC\<version>\` with the highest version, compared by number parts.
fn newest_msvc_tool(vswhere_out: &str) -> Option<PathBuf> {
    let key = |line: &str| -> Vec<u32> {
        line.split('\\')
            .skip_while(|p| !p.eq_ignore_ascii_case("MSVC"))
            .nth(1)
            .map(|v| v.split('.').filter_map(|p| p.parse().ok()).collect())
            .unwrap_or_default()
    };
    vswhere_out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .max_by_key(|l| key(l))
        .map(PathBuf::from)
}

fn build_release(res: &Path, msvc: &Path) -> Result<PathBuf, String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    // `--target` keeps these flags off the build scripts.
    run_checked(
        Command::new(cargo)
            .args(BUILD_ARGS)
            .args(["--target", TARGET])
            .env("CARGO_ENCODED_RUSTFLAGS", rustflags(res))
            .env_remove("RUSTFLAGS")
            .envs(build_env(msvc))
            .current_dir(workspace_root()),
    )?;
    let exe = target_dir()
        .join(TARGET)
        .join("release")
        .join("anyplay.exe");
    if exe.is_file() {
        Ok(exe)
    } else {
        Err(format!("{} was not built", exe.display()))
    }
}

/// The one source for the .ico, the .icns and the window icon.
#[cfg(test)]
pub(crate) const MASTER_ICON: &str = "packaging/brand/anyplay.png";

/// A PNG as (width, height, RGBA8).
#[cfg(test)]
pub(crate) fn decode_png(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("PNG too large")?];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .chunks(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buf
            .chunks(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err("indexed PNG was not expanded".into()),
    };
    Ok((info.width, info.height, rgba))
}

/// Each image in an .ico as (side, RGBA). Only PNG entries are read: our .ico has no BMP ones.
#[cfg(test)]
pub(crate) fn ico_images(bytes: &[u8]) -> Result<Vec<(u32, Vec<u8>)>, String> {
    let word = |at: usize| {
        bytes
            .get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    let dword = |at: usize| {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    if word(0) != Some(0) || word(2) != Some(1) {
        return Err("not an ico file".into());
    }
    let count = word(4).ok_or("truncated header")? as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let entry = 6 + 16 * i;
        let len = dword(entry + 8).ok_or("truncated directory")?;
        let at = dword(entry + 12).ok_or("truncated directory")?;
        let data = bytes.get(at..at + len).ok_or("entry runs past the end")?;
        if !data.starts_with(b"\x89PNG") {
            return Err(format!("entry {i} is not PNG"));
        }
        let (w, h, rgba) = decode_png(data)?;
        // The directory stores 256 as 0.
        let listed = |b: u8| if b == 0 { 256 } else { u32::from(b) };
        if w != h || listed(bytes[entry]) != w || listed(bytes[entry + 1]) != h {
            return Err(format!(
                "entry {i}: directory and PNG sizes differ ({w}x{h})"
            ));
        }
        out.push((w, rgba));
    }
    Ok(out)
}

/// Root mean square difference per channel (0..255) between `image` and the square master
/// reduced to `side` by area average. RMS, not the mean: the icon is mostly flat background,
/// which would dilute a wrong shape.
#[cfg(test)]
pub(crate) fn distance_from_master(
    master: &[u8],
    master_side: u32,
    image: &[u8],
    side: u32,
) -> f64 {
    let (m, s) = (master_side as usize, side as usize);
    assert_eq!(master.len(), 4 * m * m, "master is not square RGBA");
    assert_eq!(image.len(), 4 * s * s, "image is not square RGBA");
    let span = |i: usize| (i * m / s)..((i + 1) * m / s).max(i * m / s + 1);
    let mut total = 0.0;
    for y in 0..s {
        for x in 0..s {
            let mut sum = [0u64; 4];
            let mut n = 0;
            for my in span(y) {
                for mx in span(x) {
                    let p = 4 * (my * m + mx);
                    for c in 0..4 {
                        sum[c] += u64::from(master[p + c]);
                    }
                    n += 1;
                }
            }
            for c in 0..4 {
                let want = sum[c] as f64 / f64::from(n);
                let e = want - f64::from(image[4 * (y * s + x) + c]);
                total += e * e;
            }
        }
    }
    (total / (4 * s * s) as f64).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    const DEPS_BIN: &[&str] = &[
        "avcodec-63.dll",
        "avdevice-63.dll",
        "avfilter-12.dll",
        "avformat-63.dll",
        "avutil-61.dll",
        "ffmpeg.exe",
        "ffprobe.exe",
        "libheif.dll",
        "libmpv-2.dll",
        "libraw_r.dll",
        "libsrt.dll",
        "swresample-7.dll",
        "swscale-10.dll",
    ];

    #[test]
    fn files_from_deps_takes_every_dll_and_both_tools() {
        let mut all = names(DEPS_BIN);
        all.extend(names(&[
            "mpv.def",
            "notes.txt",
            "libfuture-1.dll",
            "FFPROBE.EXE.bak",
        ]));
        let got = files_from_deps(&all).unwrap();
        assert!(
            got.contains(&"libfuture-1.dll".to_string()),
            "a new DLL ships"
        );
        assert!(
            !got.iter()
                .any(|n| n.ends_with(".def") || n.ends_with(".txt") || n.ends_with(".bak"))
        );
        assert_eq!(got.len(), DEPS_BIN.len() + 1);
    }

    #[test]
    fn files_from_deps_names_each_missing_piece() {
        let err = files_from_deps(&names(&["avcodec-63.dll", "ffprobe.exe"])).unwrap_err();
        for want in [
            "libmpv-2.dll",
            "ffmpeg.exe",
            "avformat-*.dll",
            "swscale-*.dll",
        ] {
            assert!(err.contains(want), "{err}");
        }
        assert!(!err.contains("ffprobe.exe"), "{err}");
    }

    #[test]
    fn missing_imports_finds_a_dll_that_is_neither_shipped_nor_system() {
        let dir = temp("imports");
        std::fs::write(
            dir.join("a.dll"),
            pe::build_test_image(
                &[
                    "kernel32.dll",
                    "b.dll",
                    "VCRUNTIME140.dll",
                    "api-ms-win-crt-heap-l1-1-0.dll",
                ],
                &[],
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("b.dll"),
            pe::build_test_image(&["KERNEL32.dll", "nowhere.dll"], &[]),
        )
        .unwrap();
        std::fs::write(dir.join("readme.txt"), "not a PE").unwrap();
        let missing = missing_imports(&dir).unwrap();
        assert_eq!(
            missing,
            [
                "a.dll imports vcruntime140.dll",
                "b.dll imports nowhere.dll"
            ]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_imports_rejects_a_dll_that_is_not_a_pe_file() {
        let dir = temp("notpe");
        std::fs::write(dir.join("broken.dll"), "text").unwrap();
        assert!(missing_imports(&dir).unwrap_err().contains("not a PE"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn subsystem_is_read_from_the_optional_header() {
        let mut image = pe::build_test_image(&["kernel32.dll"], &[]);
        assert_eq!(pe::subsystem(&image), Some(0));
        let at = 0x80 + 24 + 68;
        image[at..at + 2].copy_from_slice(&SUBSYSTEM_WINDOWS.to_le_bytes());
        assert_eq!(pe::subsystem(&image), Some(2));
        assert_eq!(pe::subsystem(b"MZ"), None);
    }

    #[test]
    fn rustflags_are_one_encoded_list_with_the_paths_intact() {
        let flags = rustflags(Path::new("C:\\a b\\anyplay.res"));
        let parts: Vec<&str> = flags.split('\x1f').collect();
        assert_eq!(parts.len(), 5 + DELAY_LOADED.len());
        assert!(parts.contains(&"-Clink-arg=/SUBSYSTEM:WINDOWS"));
        assert!(parts.contains(&"-Clink-arg=/ENTRY:mainCRTStartup"));
        assert!(parts.contains(&"-Ctarget-feature=+crt-static"));
        assert!(parts.contains(&"-Clink-arg=C:\\a b\\anyplay.res"));
        for dll in ["libmpv-2.dll", "libraw_r.dll", "libheif.dll", "libsrt.dll"] {
            assert!(
                parts.contains(&format!("-Clink-arg=/DELAYLOAD:{dll}").as_str()),
                "{dll}"
            );
        }
        assert!(parts.contains(&"-Clink-arg=delayimp.lib"));
    }

    #[test]
    fn newest_sdk_rc_compares_versions_by_number() {
        let bin = temp("sdk");
        for v in [
            "10.0.9999.0",
            "10.0.22621.0",
            "10.0.19041.0",
            "x86",
            "10.0.26100.0",
        ] {
            std::fs::create_dir_all(bin.join(v).join("x64")).unwrap();
            if v != "10.0.26100.0" {
                std::fs::write(bin.join(v).join("x64/rc.exe"), "").unwrap();
            }
        }
        // 26100 has no rc.exe, and 9999 sorts above 22621 only as text.
        assert_eq!(
            newest_sdk_rc(&bin),
            Some(bin.join("10.0.22621.0/x64/rc.exe"))
        );
        assert_eq!(newest_sdk_rc(&bin.join("none")), None);
        std::fs::remove_dir_all(&bin).unwrap();
    }

    #[test]
    fn the_resource_files_exist_and_the_manifest_asks_for_dpi_awareness() {
        let dir = workspace_root().join("packaging/windows");
        let rc = std::fs::read_to_string(dir.join("anyplay.rc")).unwrap();
        assert!(rc.contains("anyplay.ico") && rc.contains("anyplay.manifest"));
        assert!(dir.join("anyplay.ico").is_file());
        let manifest = std::fs::read_to_string(dir.join("anyplay.manifest")).unwrap();
        assert!(manifest.contains("PerMonitorV2"));
    }

    /// The shipped sizes sit under 6; the meter bars mirrored are over 20.
    const ICON_TOLERANCE: f64 = 8.0;

    fn master() -> (u32, Vec<u8>) {
        let bytes = std::fs::read(workspace_root().join(MASTER_ICON)).unwrap();
        let (w, h, rgba) = decode_png(&bytes).unwrap();
        assert_eq!((w, h), (1024, 1024), "the master is 1024 px square");
        (w, rgba)
    }

    #[test]
    fn ico_and_icns_match_master() {
        let (side, master) = master();
        let root = workspace_root();
        let ico = ico_images(&std::fs::read(root.join("packaging/windows/anyplay.ico")).unwrap())
            .unwrap();
        let icns = crate::package_macos::icns_images(
            &std::fs::read(root.join("packaging/macos/AnyPlay.icns")).unwrap(),
        )
        .unwrap();
        let window = std::fs::read(root.join("packaging/brand/anyplay-256.png")).unwrap();
        let (w, _, window) = decode_png(&window).unwrap();

        let mut images: Vec<(String, u32, Vec<u8>)> = ico
            .into_iter()
            .map(|(s, rgba)| (format!("ico {s}"), s, rgba))
            .collect();
        images.extend(
            icns.into_iter()
                .map(|(k, s, rgba)| (format!("icns {k}"), s, rgba)),
        );
        images.push(("window".into(), w, window));

        let sizes = |prefix: &str| {
            let mut s: Vec<u32> = images
                .iter()
                .filter(|(n, ..)| n.starts_with(prefix))
                .map(|(_, s, _)| *s)
                .collect();
            s.sort_unstable();
            s.dedup();
            s
        };
        assert_eq!(sizes("ico"), [16, 32, 48, 64, 128, 256]);
        assert_eq!(sizes("icns"), [16, 32, 64, 128, 256, 512, 1024]);
        for (name, s, rgba) in &images {
            let d = distance_from_master(&master, side, rgba, *s);
            eprintln!("{name} {d:.2}");
            assert!(
                d <= ICON_TOLERANCE,
                "{name} ({s} px) is {d:.2} from the master"
            );
        }
    }

    #[test]
    fn icon_check_refuses_a_different_picture() {
        let (side, master) = master();
        assert_eq!(distance_from_master(&master, side, &master, side), 0.0);
        // The meter bars mirrored to point left, and an opaque white square (the egui logo
        // is white).
        let mirrored: Vec<u8> = master
            .chunks(4 * side as usize)
            .flat_map(|row| row.chunks(4).rev().flatten().copied())
            .collect();
        let d = distance_from_master(&master, side, &mirrored, side);
        assert!(d > ICON_TOLERANCE, "mirrored is only {d:.2} away");
        let white = vec![255; 4 * 16 * 16];
        assert!(distance_from_master(&master, side, &white, 16) > ICON_TOLERANCE);
    }

    #[test]
    fn ico_reader_refuses_other_files() {
        assert!(ico_images(b"icns").is_err());
        // One entry whose data runs past the end.
        let mut bad = vec![0, 0, 1, 0, 1, 0, 16, 16, 0, 0, 1, 0, 32, 0];
        bad.extend_from_slice(&100u32.to_le_bytes());
        bad.extend_from_slice(&22u32.to_le_bytes());
        assert!(ico_images(&bad).is_err());
    }

    #[test]
    fn the_folder_is_named_for_the_version_and_platform() {
        assert_eq!(folder_name("0.1.0"), "AnyPlay-0.1.0-windows-x64");
    }

    /// A PE32+ image with a normal import table and a delay-load table, as MSVC writes them
    /// (attribute 1: the delay descriptors hold RVAs).
    pub(super) fn image_with_delay(imports: &[&str], delayed: &[&str]) -> Vec<u8> {
        let va = 0x1000usize;
        let raw = 0x400usize;
        let imp = 0;
        let del = (imports.len() + 1) * 20;
        let strings = del + (delayed.len() + 1) * 32;
        let mut sec = vec![0u8; strings];
        for (i, name) in imports.iter().chain(delayed).enumerate() {
            let rva = (va + sec.len()) as u32;
            sec.extend_from_slice(name.as_bytes());
            sec.push(0);
            if i < imports.len() {
                let at = imp + i * 20 + 12;
                sec[at..at + 4].copy_from_slice(&rva.to_le_bytes());
            } else {
                let at = del + (i - imports.len()) * 32;
                sec[at..at + 4].copy_from_slice(&1u32.to_le_bytes());
                sec[at + 4..at + 8].copy_from_slice(&rva.to_le_bytes());
            }
        }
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
        if !imports.is_empty() {
            d[dirs + 8..dirs + 12].copy_from_slice(&((va + imp) as u32).to_le_bytes());
        }
        if !delayed.is_empty() {
            let at = dirs + 13 * 8;
            d[at..at + 4].copy_from_slice(&((va + del) as u32).to_le_bytes());
        }
        let s = opt + 240;
        d[s + 8..s + 12].copy_from_slice(&(sec.len() as u32).to_le_bytes());
        d[s + 12..s + 16].copy_from_slice(&(va as u32).to_le_bytes());
        d[s + 16..s + 20].copy_from_slice(&(sec.len() as u32).to_le_bytes());
        d[s + 20..s + 24].copy_from_slice(&(raw as u32).to_le_bytes());
        d.extend_from_slice(&sec);
        d
    }

    /// The stand-in for the real exe: Windows DLLs at start, libmpv on first use.
    fn standin_exe() -> Vec<u8> {
        let delayed: Vec<&str> = DELAY_LOADED.iter().map(|(_, dll)| *dll).collect();
        image_with_delay(&["KERNEL32.dll", "USER32.dll"], &delayed)
    }

    /// A deps folder of small PE files with the real names and the real import shape.
    fn fake_deps(tag: &str) -> PathBuf {
        let deps = temp(tag);
        let bin = deps.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for name in DEPS_BIN {
            let imports: &[&str] = match *name {
                "libmpv-2.dll" => &["kernel32.dll", "avcodec-63.dll", "avformat-63.dll"],
                // The FFmpeg plugin of libheif decodes HEVC.
                "libheif.dll" => &["kernel32.dll", "avcodec-63.dll"],
                "ffprobe.exe" | "ffmpeg.exe" => &["kernel32.dll", "avformat-63.dll"],
                _ => &["kernel32.dll"],
            };
            std::fs::write(bin.join(name), pe::build_test_image(imports, &[])).unwrap();
        }
        std::fs::write(bin.join("mpv.def"), "EXPORTS").unwrap();
        deps
    }

    /// Names directly under the one folder of a zip listing.
    fn zip_root(entries: &[String], root: &str) -> BTreeSet<String> {
        entries
            .iter()
            .filter_map(|e| e.strip_prefix(&format!("{root}/")))
            .filter_map(|rest| rest.split('/').next())
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .collect()
    }

    fn list_zip(zip: &Path) -> Vec<String> {
        let out = Command::new(bsdtar()).arg("-tf").arg(zip).output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn windows_zip_layout() {
        let deps = fake_deps("layout-deps");
        let out = temp("layout-out");
        let docs = out.join("built-docs");
        docs::stand_in(&docs);
        let exe = out.join("built.exe");
        std::fs::write(&exe, standin_exe()).unwrap();
        let (folder, zip) = stage_and_zip_into(&exe, &deps, &docs, &out.join("pkg")).unwrap();
        let root = folder_name(&version().unwrap());
        let entries = list_zip(&zip);
        assert!(
            entries.iter().all(|e| e.starts_with(&format!("{root}/"))),
            "one folder: {entries:?}"
        );
        assert_eq!(
            zip_root(&entries, &root),
            BTreeSet::from([
                EXE_NAME.into(),
                "docs".into(),
                "licenses".into(),
                "runtime".into()
            ]),
            "{entries:?}"
        );
        let has = |f: &str| entries.iter().any(|e| e == &format!("{root}/{f}"));
        for f in DEPS_BIN {
            assert!(has(&format!("runtime/{f}")), "missing runtime/{f}");
        }
        assert!(!entries.iter().any(|e| e.ends_with("mpv.def")));
        for (_, name) in crate::package::NOTICE_FILES {
            assert!(has(&format!("licenses/{name}")), "missing licenses/{name}");
        }
        assert!(has("licenses/SOURCES.txt"));
        for f in docs::NEEDED {
            assert!(has(&format!("docs/{f}")), "missing docs/{f}");
        }
        assert_eq!(layout_problems(&folder).unwrap(), Vec::<String>::new());
        std::fs::remove_dir_all(&deps).unwrap();
        std::fs::remove_dir_all(&out).unwrap();
    }

    #[test]
    fn delay_imports_are_read_from_the_delay_table() {
        let img = image_with_delay(&["KERNEL32.dll"], &["libmpv-2.dll", "other.dll"]);
        assert_eq!(pe::imports(&img).unwrap(), ["KERNEL32.dll"]);
        assert_eq!(delay_imports(&img).unwrap(), ["libmpv-2.dll", "other.dll"]);
        let plain = pe::build_test_image(&["libmpv-2.dll"], &[]);
        assert_eq!(delay_imports(&plain).unwrap(), Vec::<String>::new());
        assert_eq!(delay_imports(b"MZ"), None);
        let mut cut = img.clone();
        cut.truncate(0x400 + 30);
        assert_eq!(delay_imports(&cut), None, "a cut image must not panic");
    }

    #[test]
    fn delay_load_check_refuses_libmpv_in_the_normal_import_table() {
        assert_eq!(check_delay_load(&standin_exe()), Ok(()));
        let err = check_delay_load(&image_with_delay(&["kernel32.dll", "libmpv-2.dll"], &[]))
            .unwrap_err();
        assert!(err.contains("imports libmpv-2.dll at start"), "{err}");
        let err = check_delay_load(&image_with_delay(&["kernel32.dll"], &[])).unwrap_err();
        assert!(err.contains("does not delay-load libmpv-2.dll"), "{err}");
        // The loader compares names without case.
        let upper = image_with_delay(
            &["kernel32.dll"],
            &["LIBMPV-2.DLL", "LIBRAW_R.DLL", "LibHeif.dll", "LIBSRT.DLL"],
        );
        assert_eq!(check_delay_load(&upper), Ok(()));
        // Every deps DLL that the exe links is delay-loaded, not only libmpv.
        let err = check_delay_load(&image_with_delay(
            &["kernel32.dll", "libheif.dll"],
            &[LIBMPV, "libraw_r.dll"],
        ))
        .unwrap_err();
        assert!(err.contains("libheif.dll"), "{err}");
        assert!(check_delay_load(b"text").is_err());
    }

    #[test]
    fn layout_problems_name_each_fault() {
        let dir = temp("problems");
        std::fs::create_dir_all(dir.join("runtime")).unwrap();
        std::fs::write(
            dir.join(EXE_NAME),
            image_with_delay(&["kernel32.dll", "avutil-61.dll"], &[LIBMPV]),
        )
        .unwrap();
        std::fs::write(dir.join("ffprobe.exe"), standin_exe()).unwrap();
        std::fs::write(
            dir.join("runtime").join("avutil-61.dll"),
            image_with_delay(&["kernel32.dll"], &["gone.dll"]),
        )
        .unwrap();
        let problems = layout_problems(&dir).unwrap();
        assert_eq!(
            problems,
            [
                "not allowed at the folder root: ffprobe.exe",
                "missing at the folder root: docs",
                "missing at the folder root: licenses",
                "AnyPlay.exe imports avutil-61.dll at start, before runtime\\ is on the DLL search",
                "AnyPlay.exe delay-loads libmpv-2.dll, which runtime\\ does not hold",
                "avutil-61.dll imports gone.dll",
            ]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_package_build_requires_the_runtime_folder_in_the_exe() {
        // main.rs reads this at compile time: a packaged exe must find runtime\ or say so.
        let env = build_env(Path::new("x"));
        assert!(env.contains(&(PACKAGED_ENV, "windows".into())), "{env:?}");
    }

    #[test]
    fn the_package_build_links_the_msvc_import_library() {
        // link.exe ignores /DELAYLOAD for a dlltool import library (LNK4199).
        let dir = Path::new("C:\\t\\package\\deps-msvc");
        let env = build_env(dir);
        assert!(
            env.contains(&("MPV_LIB_DIR", dir.join("lib").into())),
            "{env:?}"
        );
        // The photo libraries come from the same folder, and a package without them fails.
        assert!(env.contains(&("LIBRAW_DIR", dir.into())), "{env:?}");
        assert!(env.contains(&("LIBHEIF_DIR", dir.into())), "{env:?}");
        assert!(
            env.contains(&("ANYPLAY_REQUIRE_PHOTO", "1".into())),
            "{env:?}"
        );
    }

    #[test]
    fn import_lib_args_name_the_def_machine_and_dll() {
        let args = import_lib_args(
            Path::new("C:\\d\\mpv.def"),
            Path::new("C:\\o\\mpv.lib"),
            LIBMPV,
        );
        assert_eq!(
            args,
            [
                "/nologo",
                "/machine:x64",
                "/def:C:\\d\\mpv.def",
                "/name:libmpv-2.dll",
                "/out:C:\\o\\mpv.lib",
            ]
        );
    }

    #[test]
    fn newest_msvc_tool_compares_versions_by_number() {
        let found = "C:\\VS\\VC\\Tools\\MSVC\\14.9.1\\bin\\Hostx64\\x64\\lib.exe\r\n\
            C:\\VS\\VC\\Tools\\MSVC\\14.44.35207\\bin\\Hostx64\\x64\\lib.exe\r\n\
            C:\\VS\\VC\\Tools\\MSVC\\14.38.33130\\bin\\Hostx64\\x64\\lib.exe\r\n";
        assert_eq!(
            newest_msvc_tool(found),
            Some(PathBuf::from(
                "C:\\VS\\VC\\Tools\\MSVC\\14.44.35207\\bin\\Hostx64\\x64\\lib.exe"
            ))
        );
        assert_eq!(newest_msvc_tool(""), None);
    }

    /// A version below `version`, for the upgrade test's older MSI.
    fn older_version(version: &str) -> Result<String, String> {
        let v: Vec<u32> = msi_version(version)?
            .split('.')
            .map(|p| p.parse().unwrap_or_default())
            .collect();
        match v[..] {
            [a, b, c] if c > 0 => Ok(format!("{a}.{b}.{}", c - 1)),
            [a, b, _] if b > 0 => Ok(format!("{a}.{}.0", b - 1)),
            [a, _, _] if a > 0 => Ok(format!("{}.0.0", a - 1)),
            _ => Err(format!("no version is below {version}")),
        }
    }

    /// The UpgradeCode as first released. Changing it would leave old installs behind.
    const PINNED_UPGRADE_CODE: &str = "F818C864-A9BA-4770-A402-3E73CF701A41";

    fn main_wxs() -> String {
        std::fs::read_to_string(workspace_root().join("packaging/windows/anyplay.wxs")).unwrap()
    }

    /// The values of every `name="..."` attribute in `xml`.
    fn attr_values(xml: &str, name: &str) -> Vec<String> {
        let key = format!(" {name}=\"");
        xml.match_indices(&key)
            .map(|(at, _)| {
                let rest = &xml[at + key.len()..];
                rest[..rest.find('"').unwrap()].to_string()
            })
            .collect()
    }

    #[test]
    fn wxs_lists_every_package_file() {
        let deps = fake_deps("wxs-deps");
        let folder = temp("wxs-layout").join("AnyPlay");
        let exe = deps.join("standin.exe");
        std::fs::write(&exe, standin_exe()).unwrap();
        let docs = deps.join("built-docs");
        docs::stand_in(&docs);
        stage(&exe, &deps, &docs, &folder).unwrap();
        let layout = package_files(&folder).unwrap();
        assert!(layout.len() > DEPS_BIN.len() + 2, "{layout:?}");
        assert!(!layout.iter().any(|f| f.ends_with(".def")), "{layout:?}");

        let wxs = files_wxs(&layout).unwrap();
        let mut sources: Vec<String> = attr_values(&wxs, "Source")
            .iter()
            .map(|s| s.replace('\\', "/"))
            .collect();
        sources.sort();
        assert_eq!(sources, layout, "every file and nothing else");
        // One component each, so uninstall and upgrade track every file on its own.
        let components = wxs.matches("<Component ").count() + wxs.matches("<Component>").count();
        assert_eq!(components, layout.len(), "{wxs}");
        assert_eq!(
            attr_values(&wxs, "Id")
                .iter()
                .filter(|i| *i == "AnyPlayExe")
                .count(),
            1
        );
        assert!(
            wxs.contains(r#"<ComponentGroup Id="PackageFiles" Directory="APPLICATIONFOLDER">"#)
        );

        let main = main_wxs();
        assert!(
            !main.contains("<File ") && !main.contains("<Files "),
            "files come from files.wxs only"
        );
        assert_eq!(
            main.matches(r#"<ComponentGroupRef Id="PackageFiles" />"#)
                .count(),
            1
        );
        for target in attr_values(&main, "Target") {
            assert_eq!(target, "[#AnyPlayExe]");
        }
        std::fs::remove_dir_all(&deps).unwrap();
        std::fs::remove_dir_all(folder.parent().unwrap()).unwrap();
    }

    #[test]
    fn files_wxs_puts_subfolder_files_in_their_subdirectory() {
        let wxs = files_wxs(&names(&[
            "AnyPlay.exe",
            "licenses/GPL-3.0.txt",
            "runtime/libmpv-2.dll",
            "runtime/R&D.dll",
            "docs/assets/site.css",
        ]))
        .unwrap();
        assert!(wxs.contains(r#"<Component Subdirectory="runtime"><File Source="runtime\libmpv-2.dll" /></Component>"#), "{wxs}");
        assert!(wxs.contains(r#"<Component Subdirectory="licenses"><File Source="licenses\GPL-3.0.txt" /></Component>"#), "{wxs}");
        assert!(wxs.contains(r#"Source="runtime\R&amp;D.dll""#), "{wxs}");
        assert!(wxs.contains(r#"<Component Subdirectory="docs\assets"><File Source="docs\assets\site.css" /></Component>"#), "{wxs}");
        assert!(wxs.contains(r#"<Component><File Id="AnyPlayExe" Source="AnyPlay.exe" KeyPath="yes" /></Component>"#), "{wxs}");
    }

    #[test]
    fn wxs_offers_open_with_and_sets_no_default() {
        let exts = open_with_extensions().unwrap();
        let wxs = open_with_wxs(&exts).unwrap();
        let open = "&quot;[#AnyPlayExe]&quot; &quot;%1&quot;";
        assert!(wxs.contains(r#"<ComponentGroup Id="OpenWith" Directory="APPLICATIONFOLDER">"#));
        assert!(wxs.contains(&format!(
            r#"<RegistryKey Root="HKMU" Key="Software\Classes\Applications\{EXE_NAME}" ForceDeleteOnUninstall="yes">"#
        )));
        assert!(wxs.contains(&format!(
            r#"<RegistryKey Root="HKMU" Key="Software\Classes\{OPEN_WITH_PROGID}" ForceDeleteOnUninstall="yes">"#
        )));
        assert_eq!(
            wxs.matches(&format!(
                r#"Key="shell\open\command" Type="string" Value="{open}""#
            ))
            .count(),
            2,
            "{wxs}"
        );
        for e in &exts {
            assert!(
                wxs.contains(&format!(
                    r#"Key="SupportedTypes" Name=".{e}" Type="string""#
                )),
                "{e}"
            );
            assert!(
                wxs.contains(&format!(
                    r#"<RegistryValue Root="HKMU" Key="Software\Classes\.{e}\OpenWithProgids" Name="{OPEN_WITH_PROGID}" Type="string" Value="" />"#
                )),
                "{e}"
            );
        }
        // Every value under an extension key names the ProgID: none is the default value, and
        // no shared key goes whole on uninstall.
        let under_ext: Vec<&str> = wxs
            .lines()
            .filter(|l| l.contains(r#"Key="Software\Classes\."#))
            .collect();
        assert_eq!(under_ext.len(), exts.len());
        for l in under_ext {
            assert!(l.contains(&format!(r#"Name="{OPEN_WITH_PROGID}""#)), "{l}");
            assert!(!l.contains("ForceDelete"), "{l}");
        }
        assert_eq!(wxs.matches("HKCR").count() + wxs.matches("HKLM").count(), 0);
        assert!(!wxs.contains("UserChoice"));
        assert_eq!(
            main_wxs()
                .matches(r#"<ComponentGroupRef Id="OpenWith" />"#)
                .count(),
            1
        );
        assert!(open_with_wxs(&[]).is_err());
    }

    #[test]
    fn files_wxs_needs_the_exe_at_the_top() {
        let err = files_wxs(&names(&["runtime/anyplay.exe", "GPL-3.0.txt"])).unwrap_err();
        assert!(err.contains(EXE_NAME), "{err}");
        assert!(files_wxs(&[]).is_err());
    }

    #[test]
    fn package_files_walks_subfolders_with_forward_slashes() {
        let dir = temp("walk");
        std::fs::create_dir_all(dir.join("runtime/deep")).unwrap();
        std::fs::create_dir_all(dir.join("empty")).unwrap();
        for f in ["AnyPlay.exe", "runtime/a.dll", "runtime/deep/b.txt"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        assert_eq!(
            package_files(&dir).unwrap(),
            ["AnyPlay.exe", "runtime/a.dll", "runtime/deep/b.txt"]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn wxs_upgrade_code_is_stable() {
        let main = main_wxs();
        assert_eq!(attr_values(&main, "UpgradeCode"), [PINNED_UPGRADE_CODE]);
        // A fresh ProductCode each build plus MajorUpgrade is what replaces the older install.
        assert!(attr_values(&main, "ProductCode").is_empty());
        assert!(main.contains("<MajorUpgrade "));
        assert_eq!(attr_values(&main, "Version"), ["$(Version)"]);
        assert_eq!(attr_values(&main, "Scope"), ["perUserOrMachine"]);
    }

    #[test]
    fn wxs_installs_per_user_to_local_app_data_programs() {
        let main = main_wxs();
        assert!(main.contains(r#"Value="[LocalAppDataFolder]Programs\AnyPlay""#));
        assert!(main.contains(r#"<Property Id="WixAppFolder" Value="WixPerUserFolder" />"#));
        assert!(
            main.contains(r#"Id="WixPerMachineFolder""#)
                && main.contains(r#"Value="[%ProgramW6432]\AnyPlay""#)
        );
        assert!(
            main.contains(r#"<Feature Id="DesktopShortcut" Title="Desktop shortcut" Level="2">"#),
            "desktop shortcut is off by default"
        );
        let wxl = std::fs::read_to_string(workspace_root().join("packaging/windows/anyplay.wxl"))
            .unwrap();
        for id in [
            "MaintenanceWelcomeDlgDescription",
            "VerifyReadyDlgRemoveText",
        ] {
            let at = wxl
                .find(&format!("Id=\"{id}\""))
                .unwrap_or_else(|| panic!("no {id}"));
            let line = wxl[at..].lines().next().unwrap();
            assert!(
                line.contains(r"%APPDATA%\AnyPlay")
                    && line.contains(r"%LOCALAPPDATA%\AnyPlay\crash"),
                "{line}"
            );
        }
    }

    #[test]
    fn msi_version_takes_the_numeric_part() {
        assert_eq!(msi_version("0.1.0").unwrap(), "0.1.0");
        assert_eq!(msi_version("1.2.3-beta.1+abc").unwrap(), "1.2.3");
        for bad in ["1.2", "1.2.x", "256.0.0", "1.256.0", "1.2.65536", ""] {
            assert!(msi_version(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn older_version_is_lower_in_the_first_three_fields() {
        assert_eq!(older_version("0.1.0").unwrap(), "0.0.0");
        assert_eq!(older_version("1.4.2").unwrap(), "1.4.1");
        assert_eq!(older_version("2.0.0").unwrap(), "1.0.0");
        assert!(older_version("0.0.0").is_err());
    }

    #[test]
    fn license_rtf_escapes_and_keeps_lines() {
        let rtf = license_rtf("a {b} c\\d\n\nnaïve");
        assert!(rtf.starts_with(r"{\rtf1\ansi"), "{rtf}");
        assert!(rtf.ends_with('}'));
        assert!(rtf.contains(r"a \{b\} c\\d\par"), "{rtf}");
        assert!(rtf.contains(r"na\u239?ve"), "{rtf}");
        assert_eq!(rtf.matches(r"\par").count(), 2);
    }

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("anyplay-win-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    // The package tests run on Windows CI against the real exe. On another host they stage a
    // stand-in exe (a PE file that delay-loads libmpv), so the layout and the dependency walk are
    // still checked against the real DLLs from target/deps/windows-x64.
    mod package {
        use super::*;
        use std::sync::OnceLock;

        fn built() -> &'static Built {
            static BUILT: OnceLock<Result<Built, String>> = OnceLock::new();
            BUILT
                .get_or_init(|| {
                    if cfg!(windows) {
                        build()
                    } else {
                        let dir = temp("standin");
                        let exe = dir.join("anyplay.exe");
                        std::fs::write(&exe, standin_exe()).map_err(|e| e.to_string())?;
                        // No WiX off Windows: the MSI tests are Windows only.
                        stage_and_zip(&exe, &deps_dir()?).map(|(folder, zip)| Built {
                            folder,
                            zip,
                            msi: PathBuf::new(),
                        })
                    }
                })
                .as_ref()
                .unwrap_or_else(|e| panic!("cannot build the package: {e}"))
        }

        fn unzip(zip: &Path, tag: &str) -> PathBuf {
            let dir = temp(tag);
            run_checked(
                Command::new(bsdtar())
                    .arg("-xf")
                    .arg(zip)
                    .arg("-C")
                    .arg(&dir),
            )
            .unwrap();
            dir.join(folder_name(&version().unwrap()))
        }

        #[test]
        #[ignore = "long"]
        fn zip_layout() {
            let b = built();
            let root = folder_name(&version().unwrap());
            let entries = list_zip(&b.zip);
            assert!(
                entries.iter().all(|e| e.starts_with(&format!("{root}/"))),
                "one folder: {entries:?}"
            );
            assert_eq!(
                zip_root(&entries, &root),
                BTreeSet::from([
                    EXE_NAME.into(),
                    docs::FOLDER.into(),
                    LICENSES.into(),
                    RUNTIME.into()
                ]),
                "{entries:?}"
            );
            let has = |f: &str| entries.iter().any(|e| e == &format!("{root}/{f}"));
            for f in [
                "libmpv-2.dll",
                "libraw_r.dll",
                "libheif.dll",
                "libsrt.dll",
                "avcodec-63.dll",
                "avformat-63.dll",
                "avutil-61.dll",
                "avfilter-12.dll",
                "avdevice-63.dll",
                "swscale-10.dll",
                "swresample-7.dll",
                "ffprobe.exe",
                "ffmpeg.exe",
            ] {
                assert!(
                    has(&format!("runtime/{f}")),
                    "missing runtime/{f} in {entries:?}"
                );
            }
            for f in [
                "MIT-AnyPlay.txt",
                "GPL-3.0.txt",
                "LGPL-2.1.txt",
                "LGPL-3.0.txt",
                "THIRD-PARTY-NOTICES.txt",
                "OFL.txt",
                "OFL-Mono.txt",
                "OFL-Unifont.txt",
                "SOURCES.txt",
            ] {
                assert!(
                    has(&format!("licenses/{f}")),
                    "missing licenses/{f} in {entries:?}"
                );
            }
            for f in docs::NEEDED {
                assert!(has(&format!("docs/{f}")), "missing docs/{f} in {entries:?}");
            }
            assert_eq!(
                b.zip.file_name().unwrap().to_string_lossy(),
                format!("{root}.zip")
            );
        }

        #[test]
        #[ignore = "long"]
        fn zip_no_missing_dlls() {
            let dir = unzip(&built().zip, "nomissing");
            let problems = layout_problems(&dir).unwrap();
            assert!(problems.is_empty(), "{}", problems.join("\n"));
            // Every PE file was seen, not just a subset.
            let pes = std::fs::read_dir(dir.join(RUNTIME))
                .unwrap()
                .filter_map(|e| e.ok())
                .filter(|e| is_pe(&e.file_name().to_string_lossy()))
                .count();
            assert!(pes >= 10, "only {pes} PE files");
            std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
        }

        /// The real exe from the zip, read through its PE tables.
        #[cfg(windows)]
        #[test]
        #[ignore = "long"]
        fn exe_delay_loads_libmpv() {
            let dir = unzip(&built().zip, "delayload");
            let exe = std::fs::read(dir.join(EXE_NAME)).unwrap();
            let delayed = delay_imports(&exe).unwrap();
            assert!(
                delayed.iter().any(|n| n.eq_ignore_ascii_case(LIBMPV)),
                "delay table: {delayed:?}"
            );
            let normal = pe::imports(&exe).unwrap();
            assert!(
                !normal.iter().any(|n| n.eq_ignore_ascii_case(LIBMPV)),
                "import table: {normal:?}"
            );
            std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
        }

        /// Unzips to a path with a space, away from the checkout and its target/deps.
        #[cfg(windows)]
        fn moved_package(tag: &str) -> PathBuf {
            let dir = unzip(&built().zip, tag);
            let moved = dir.parent().unwrap().join("Any Play");
            std::fs::rename(&dir, &moved).unwrap();
            moved
        }

        /// System directories only, so DLLs that CI put on PATH cannot hide one that the zip
        /// lacks.
        #[cfg(windows)]
        fn system_path() -> String {
            let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
            format!("{root}\\System32;{root}")
        }

        #[cfg(windows)]
        #[test]
        #[ignore = "long"]
        fn zip_runs_from_other_path() {
            use crate::package::run_bounded;
            use std::time::Duration;
            let moved = moved_package("runs");
            let out = run_bounded(
                Command::new(moved.join(EXE_NAME))
                    .env("PATH", system_path())
                    .arg("--version"),
                Duration::from_secs(30),
            )
            .unwrap();
            assert!(
                out.status.success(),
                "--version exit {:?}: {}",
                out.status.code(),
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(
                String::from_utf8_lossy(&out.stdout).contains(&version().unwrap()),
                "{}",
                String::from_utf8_lossy(&out.stdout)
            );
            // The bundled ffprobe reads the file through the DLLs beside it in runtime\.
            let media = target_dir().join("test-media/h264_709.mp4");
            assert!(media.is_file(), "run `cargo xtask gen-media`");
            let out = run_bounded(
                Command::new(moved.join(RUNTIME).join("ffprobe.exe"))
                    .env("PATH", system_path())
                    .args(["-v", "error", "-show_format", "-i"])
                    .arg(&media),
                Duration::from_secs(30),
            )
            .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(String::from_utf8_lossy(&out.stdout).contains("format_name"));
            std::fs::remove_dir_all(moved.parent().unwrap()).unwrap();
        }

        /// The unzipped package opens a test file and exits by itself. `main` loads libmpv and
        /// the FFmpeg DLLs from runtime\ before the window, so a runner without a GL context
        /// still proves the DLL search; only the picture part is then reported as a skip.
        #[cfg(windows)]
        #[test]
        #[ignore = "long"]
        fn packaged_app_opens_file() {
            use crate::package::{report_skip, run_bounded};
            use std::time::Duration;
            let moved = moved_package("opens");
            let media = target_dir().join("test-media/h264_709.mp4");
            assert!(media.is_file(), "run `cargo xtask gen-media`");
            let out = run_bounded(
                Command::new(moved.join(EXE_NAME))
                    .env("PATH", system_path())
                    .arg("--exit-after-first-frame")
                    .arg(&media),
                Duration::from_secs(60),
            )
            .unwrap();
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(
                !stderr.contains("runtime\\"),
                "a DLL did not load: {stderr}"
            );
            if !out.status.success() && stderr.contains("cannot open the window") {
                assert_eq!(out.status.code(), Some(1), "{stderr}");
                report_skip(
                    "packaged_app_opens_file",
                    "no GL context for the window; the DLLs loaded from runtime\\",
                );
            } else {
                assert!(out.status.success(), "open: {stderr}");
            }
            std::fs::remove_dir_all(moved.parent().unwrap()).unwrap();
        }

        /// The real exe without runtime\ names the file and exits, with no loader crash.
        #[cfg(windows)]
        #[test]
        #[ignore = "long"]
        fn packaged_app_without_runtime_names_the_file() {
            use crate::package::run_bounded;
            use std::time::Duration;
            let moved = moved_package("noruntime");
            std::fs::remove_dir_all(moved.join(RUNTIME)).unwrap();
            let out = run_bounded(
                Command::new(moved.join(EXE_NAME))
                    .env("PATH", system_path())
                    .env("ANYPLAY_NO_DIALOG", "1")
                    .arg("--exit-after-ms")
                    .arg("100"),
                Duration::from_secs(30),
            )
            .unwrap();
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(1), "{stderr}");
            assert!(stderr.contains("runtime\\libmpv-2.dll"), "{stderr}");
            std::fs::remove_dir_all(moved.parent().unwrap()).unwrap();
        }

        #[cfg(windows)]
        #[test]
        #[ignore = "long"]
        fn zip_no_console_window() {
            let dir = unzip(&built().zip, "subsystem");
            let exe = std::fs::read(dir.join(EXE_NAME)).unwrap();
            assert_eq!(pe::subsystem(&exe), Some(SUBSYSTEM_WINDOWS));
            std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
            // `--version` still prints through redirected output; zip_runs_from_other_path
            // checks that text.
        }

        // The MSI tests install into this runner's own user profile, so they take turns and
        // remove what they installed even when an assertion fails.
        #[cfg(windows)]
        mod msi {
            use super::*;
            use crate::package::run_bounded;
            use std::sync::Mutex;
            use std::time::Duration;

            static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

            fn env_dir(var: &str) -> PathBuf {
                PathBuf::from(std::env::var_os(var).unwrap_or_else(|| panic!("no {var}")))
            }

            fn install_dir() -> PathBuf {
                env_dir("LOCALAPPDATA").join("Programs").join("AnyPlay")
            }

            fn start_menu_link() -> PathBuf {
                env_dir("APPDATA").join(r"Microsoft\Windows\Start Menu\Programs\AnyPlay.lnk")
            }

            fn desktop_link() -> PathBuf {
                env_dir("USERPROFILE").join(r"Desktop\AnyPlay.lnk")
            }

            /// `msiexec` in quiet mode with a verbose log; 3010 is success with a reboot due.
            fn msiexec(op: &str, msi: &Path, tag: &str) {
                let log = msi.with_file_name(format!("msiexec-{tag}.log"));
                let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
                let status = Command::new(Path::new(&root).join(r"System32\msiexec.exe"))
                    .arg(op)
                    .arg(msi)
                    .args(["/qn", "/norestart", "/l*v"])
                    .arg(&log)
                    .status()
                    .unwrap();
                if !matches!(status.code(), Some(0 | 3010)) {
                    // The log is UTF-16; the last lines name the failing action.
                    let raw = std::fs::read(&log).unwrap_or_default();
                    let wide: Vec<u16> = raw
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| u16::from_le_bytes(*c))
                        .collect();
                    let text = String::from_utf16_lossy(&wide);
                    let tail: Vec<&str> = text.lines().rev().take(60).collect();
                    let tail: Vec<&str> = tail.into_iter().rev().collect();
                    panic!(
                        "msiexec {op} {} exit {status}:\n{}",
                        msi.display(),
                        tail.join("\n")
                    );
                }
            }

            /// Versions of the installed products with our UpgradeCode, as Windows Installer
            /// lists them for this user and the machine: the installed programs entries.
            fn installed_versions() -> Vec<String> {
                let script = format!(
                    "$i = New-Object -ComObject WindowsInstaller.Installer; \
                     foreach ($p in $i.RelatedProducts('{{{PINNED_UPGRADE_CODE}}}')) \
                     {{ $i.ProductInfo($p, 'VersionString') }}"
                );
                let out = run_bounded(
                    Command::new("powershell.exe").args([
                        "-NoProfile",
                        "-NonInteractive",
                        "-Command",
                        &script,
                    ]),
                    Duration::from_secs(60),
                )
                .unwrap();
                assert!(
                    out.status.success(),
                    "{}",
                    String::from_utf8_lossy(&out.stderr)
                );
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect()
            }

            /// `reg query` output for one value (`None` is the default value), or `None` when
            /// the key or the value is not there.
            fn reg_value(key: &str, name: Option<&str>) -> Option<String> {
                let mut cmd = Command::new("reg.exe");
                cmd.args(["query", key]);
                match name {
                    Some(n) => cmd.args(["/v", n]),
                    None => cmd.arg("/ve"),
                };
                let out = run_bounded(&mut cmd, Duration::from_secs(30)).unwrap();
                out.status
                    .success()
                    .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
            }

            /// The data of a key's default value; a missing key and "(value not set)" are both
            /// `None`, since writing a subkey creates the parent key with no default.
            fn default_data(key: &str) -> Option<String> {
                let out = reg_value(key, None)?;
                let line = out.lines().find(|l| l.contains("(Default)"))?;
                let data = line
                    .split_once("REG_")?
                    .1
                    .split_once(char::is_whitespace)?
                    .1
                    .trim();
                (data != "(value not set)").then(|| data.to_string())
            }

            fn reg_key_exists(key: &str) -> bool {
                let out = run_bounded(
                    Command::new("reg.exe").args(["query", key]),
                    Duration::from_secs(30),
                )
                .unwrap();
                out.status.success()
            }

            const CLASSES: &str = r"HKCU\Software\Classes";

            /// The Open With entries that a per-user install writes (ADR 0014), as present or not.
            fn open_with_entries() -> Vec<(String, bool)> {
                let app = format!(r"{CLASSES}\Applications\{EXE_NAME}");
                let progid = format!(r"{CLASSES}\{OPEN_WITH_PROGID}");
                vec![
                    (
                        ".mov OpenWithProgids".into(),
                        reg_value(
                            &format!(r"{CLASSES}\.mov\OpenWithProgids"),
                            Some(OPEN_WITH_PROGID),
                        )
                        .is_some(),
                    ),
                    (
                        ".mxf OpenWithProgids".into(),
                        reg_value(
                            &format!(r"{CLASSES}\.mxf\OpenWithProgids"),
                            Some(OPEN_WITH_PROGID),
                        )
                        .is_some(),
                    ),
                    (
                        "SupportedTypes .mov".into(),
                        reg_value(&format!(r"{app}\SupportedTypes"), Some(".mov")).is_some(),
                    ),
                    ("Applications key".into(), reg_key_exists(&app)),
                    ("ProgID key".into(), reg_key_exists(&progid)),
                ]
            }

            /// Uninstalls each MSI on drop, so a failed assertion leaves the runner clean.
            struct Uninstall(Vec<PathBuf>);
            impl Drop for Uninstall {
                fn drop(&mut self) {
                    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
                    for msi in &self.0 {
                        let _ = Command::new(Path::new(&root).join(r"System32\msiexec.exe"))
                            .arg("/x")
                            .arg(msi)
                            .args(["/qn", "/norestart"])
                            .status();
                    }
                }
            }

            fn assert_clean() {
                assert_eq!(installed_versions(), Vec::<String>::new());
                assert!(
                    !install_dir().exists(),
                    "{} is there",
                    install_dir().display()
                );
                assert!(
                    !start_menu_link().exists(),
                    "{} is there",
                    start_menu_link().display()
                );
            }

            #[test]
            #[ignore = "long"]
            fn msi_installs_runs_uninstalls() {
                let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
                let b = built();
                assert_clean();
                let _undo = Uninstall(vec![b.msi.clone()]);
                let mov_default = default_data(&format!(r"{CLASSES}\.mov"));
                for (what, there) in open_with_entries() {
                    assert!(!there, "{what} is there before the install");
                }

                // No properties: per user is the default.
                msiexec("/i", &b.msi, "install");
                for (what, there) in open_with_entries() {
                    assert!(there, "the install did not write {what}");
                }
                let command = reg_value(
                    &format!(r"{CLASSES}\{OPEN_WITH_PROGID}\shell\open\command"),
                    None,
                )
                .unwrap();
                assert!(
                    command.contains(&format!(r#"\AnyPlay\{EXE_NAME}" "%1""#)),
                    "{command}"
                );
                assert_eq!(
                    default_data(&format!(r"{CLASSES}\.mov")),
                    mov_default,
                    "the install changed the default app of .mov"
                );
                assert_eq!(
                    installed_versions(),
                    [msi_version(&version().unwrap()).unwrap()]
                );
                assert_eq!(
                    package_files(&install_dir()).unwrap(),
                    package_files(&b.folder).unwrap(),
                    "the installed folder is the portable layout"
                );
                assert!(start_menu_link().is_file(), "no Start menu shortcut");
                assert!(
                    !desktop_link().exists(),
                    "a desktop shortcut without the tick"
                );
                let pf = PathBuf::from(std::env::var("ProgramW6432").unwrap()).join("AnyPlay");
                assert!(!pf.exists(), "a per-user install wrote {}", pf.display());

                let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
                let out = run_bounded(
                    Command::new(install_dir().join("AnyPlay.exe"))
                        .env("PATH", format!("{root}\\System32;{root}"))
                        .arg("--version"),
                    Duration::from_secs(30),
                )
                .unwrap();
                assert!(
                    out.status.success(),
                    "{}",
                    String::from_utf8_lossy(&out.stderr)
                );
                assert!(String::from_utf8_lossy(&out.stdout).contains(&version().unwrap()));

                msiexec("/x", &b.msi, "uninstall");
                assert_clean();
                for (what, there) in open_with_entries() {
                    assert!(!there, "the uninstall left {what}");
                }
            }

            #[test]
            #[ignore = "long"]
            fn msi_upgrade_replaces_older() {
                let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
                let b = built();
                assert_clean();
                let current = msi_version(&version().unwrap()).unwrap();
                let older = older_version(&current).unwrap();
                let dir = temp("older-msi");
                let older_msi =
                    build_msi(&b.folder, &older, &dir.join("AnyPlay-older.msi")).unwrap();
                let _undo = Uninstall(vec![b.msi.clone(), older_msi.clone()]);

                msiexec("/i", &older_msi, "older");
                assert_eq!(installed_versions(), std::slice::from_ref(&older));
                msiexec("/i", &b.msi, "upgrade");
                assert_eq!(installed_versions(), [current], "one entry, the newer one");
                assert!(install_dir().join("AnyPlay.exe").is_file());
                assert!(start_menu_link().is_file());

                msiexec("/x", &b.msi, "uninstall-upgraded");
                assert_clean();
                std::fs::remove_dir_all(&dir).unwrap();
            }
        }

        #[test]
        #[ignore = "long"]
        fn zip_size() {
            let line = size_verdict("windows folder", dir_size(&built().folder).unwrap()).unwrap();
            println!("{line}");
            println!(
                "zip {:.1} MB",
                std::fs::metadata(&built().zip).unwrap().len() as f64 / 1e6
            );
        }
    }
}
