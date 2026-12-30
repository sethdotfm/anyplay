//! The LUT of the picture (ADR 0012): the FFmpeg `lut3d` filter in mpv's video chain, under the
//! label `lut`, and a user shader for the pictures that the filter cannot take. Both work on the
//! encoded RGB values, which is what a log to Rec.709 table expects. The audio tap and the scans
//! read the file, not this chain.

use crate::core::{Core, Error};
use anyplay_probe::{Cube, parse_cube};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const LABEL: &str = "lut";

/// mpv's names of the matrices that FFmpeg's scaler converts to RGB for `lut3d`. With another one
/// (YCgCo of NotchLC, BT.2020 CL, ICtCp) mpv drops the filter and keeps the plain picture.
const SCALER_MATRICES: [&str; 6] = [
    "rgb",
    "bt.601",
    "bt.709",
    "smpte-240m",
    "bt.2020-ncl",
    "auto",
];

pub fn filter_takes(matrix: &str) -> bool {
    SCALER_MATRICES.contains(&matrix)
}

/// The mpv log line that says it took the filter out of the chain.
pub fn is_filter_failure(prefix: &str, text: &str) -> bool {
    prefix == "vf" && text.starts_with("Disabling filter lut ")
}

/// A render log line that says the shader did not run.
pub fn is_shader_failure(prefix: &str, text: &str) -> bool {
    prefix.starts_with("libmpv_render")
        && ["shader", "texture", "hook"]
            .iter()
            .any(|w| text.contains(w))
}

/// The cube as an mpv user shader. It runs on mpv's RGB before scaling and color management,
/// whatever the matrix of the file. The interpolation and the input range are those of `lut3d`.
pub fn shader(cube: &Cube) -> String {
    let n = cube.size;
    let [r, g, b] =
        std::array::from_fn(|i| (1.0 / (cube.domain[1][i] - cube.domain[0][i])).min(1.0));
    let (last, cell) = (n - 1, n - 2);
    // mpv premultiplies a picture with alpha before this hook; the table takes straight values.
    let mut out = format!(
        "//!HOOK MAIN
//!BIND HOOKED
//!BIND ANYPLAY_LUT
//!DESC anyplay LUT
vec3 lut_at(vec3 i) {{ return tex3D(ANYPLAY_LUT, (i + 0.5) / {n}.0).rgb; }}
vec4 hook() {{
    vec4 c = HOOKED_tex(HOOKED_pos);
    vec3 s = c.a > 0.0 ? c.rgb / c.a : c.rgb;
    vec3 p = clamp(s * vec3({r:?}, {g:?}, {b:?}), 0.0, 1.0) * {last}.0;
    vec3 i = min(floor(p), vec3({cell}.0));
    vec3 d = p - i;
    vec3 a, b, w;
    if (d.r > d.g) {{
        if (d.g > d.b) {{ a = vec3(1, 0, 0); b = vec3(1, 1, 0); w = d.rgb; }}
        else if (d.r > d.b) {{ a = vec3(1, 0, 0); b = vec3(1, 0, 1); w = d.rbg; }}
        else {{ a = vec3(0, 0, 1); b = vec3(1, 0, 1); w = d.brg; }}
    }} else {{
        if (d.b > d.g) {{ a = vec3(0, 0, 1); b = vec3(0, 1, 1); w = d.bgr; }}
        else if (d.b > d.r) {{ a = vec3(0, 1, 0); b = vec3(0, 1, 1); w = d.gbr; }}
        else {{ a = vec3(0, 1, 0); b = vec3(1, 1, 0); w = d.grb; }}
    }}
    vec3 v = lut_at(i) * (1.0 - w.x) + lut_at(i + a) * (w.x - w.y)
        + lut_at(i + b) * (w.y - w.z) + lut_at(i + 1.0) * w.z;
    return vec4(clamp(v, 0.0, 1.0) * c.a, c.a);
}}
//!TEXTURE ANYPLAY_LUT
//!SIZE {n} {n} {n}
//!FORMAT rgba32f
//!FILTER NEAREST
"
    );
    out.reserve(cube.table.len() * 32 + 1);
    for [r, g, b] in &cube.table {
        for v in [*r, *g, *b, 1.0] {
            for byte in v.to_le_bytes() {
                let _ = write!(out, "{byte:02x}");
            }
        }
    }
    out.push('\n');
    out
}

/// FFmpeg unescapes the graph twice: the graph parser takes off the quotes, then the filter's
/// option parser splits on `:`. So `:` and `'` are escaped for the option parser, and the quotes
/// are for the graph parser. A backslash becomes `/`; Windows accepts both.
fn graph(path: &Path) -> String {
    let p = path
        .to_string_lossy()
        .replace('\\', "/")
        .replace('\'', r"\'")
        .replace(':', r"\:")
        .replace('\'', r"'\''");
    format!("lut3d=file='{p}':interp=tetrahedral")
}

/// The `vf` entry that applies the LUT. mpv's `%n%` form takes the graph without more quoting.
pub fn filter(path: &Path) -> String {
    let g = graph(path);
    format!("@{LABEL}:lavfi=graph=%{}%{g}", g.len())
}

/// Options for a core that starts with the LUT already set. No path gives none. Before the start
/// mpv takes only the plain option name; `vf-append` is for its command line.
pub fn options(path: Option<&Path>) -> Vec<(&'static str, String)> {
    path.map(|p| ("vf", filter(p))).into_iter().collect()
}

/// Takes the LUT off, in either form, and leaves the other filters alone.
pub fn clear(core: &Core) {
    let _ = core.command(&["vf", "remove", &format!("@{LABEL}")]);
    // The app sets no other user shader.
    let _ = core.command(&["change-list", "glsl-shaders", "clr", ""]);
}

/// Sets or removes the LUT filter on a running core. The old LUT goes first, so a failed new one
/// still gives the plain picture.
pub fn apply(core: &Core, path: Option<&Path>) -> Result<(), Error> {
    clear(core);
    if let Some(p) = path {
        core.command(&["vf", "add", &filter(p)])?;
    }
    Ok(())
}

/// Puts the cube file on a running core as a shader, in place of any LUT. Returns the shader
/// file, which the caller removes when the LUT goes. The error is the reason for the operator.
pub fn apply_shader(core: &Core, cube: &Path) -> Result<PathBuf, String> {
    clear(core);
    let text = std::fs::read_to_string(cube).map_err(|e| e.to_string())?;
    let parsed = parse_cube(&text).map_err(|e| e.reason())?;
    // A new name each time: mpv keeps a shader file that it has read, by its path.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let file = cube.with_extension(format!("{n}.glsl"));
    std::fs::write(&file, shader(&parsed)).map_err(|e| e.to_string())?;
    // `append` takes the path whole: a list separator in it does not split it.
    core.command(&[
        "change-list",
        "glsl-shaders",
        "append",
        &file.to_string_lossy(),
    ])
    .map_err(|e| e.to_string())?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_makes_a_labelled_lut3d_filter() {
        let f = filter(Path::new("/tmp/a b.cube"));
        let g = "lut3d=file='/tmp/a b.cube':interp=tetrahedral";
        assert_eq!(f, format!("@lut:lavfi=graph=%{}%{g}", g.len()));
    }

    #[test]
    fn a_windows_path_escapes_its_colon_and_uses_slashes() {
        let g = graph(Path::new(r"C:\luts\it's.cube"));
        assert_eq!(g, r"lut3d=file='C\:/luts/it\'\''s.cube':interp=tetrahedral");
    }

    #[test]
    fn the_filter_takes_the_matrices_of_the_scaler_only() {
        for m in ["bt.709", "bt.601", "rgb", "bt.2020-ncl", "smpte-240m"] {
            assert!(filter_takes(m), "{m}");
        }
        for m in ["ycgco", "bt.2020-cl", "bt.2100-pq", "dolbyvision"] {
            assert!(!filter_takes(m), "{m}");
        }
    }

    #[test]
    fn the_shader_holds_the_table_in_file_order() {
        let text = "LUT_3D_SIZE 2\nDOMAIN_MAX 2 1 0.5\n\
                    0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
        let s = shader(&parse_cube(text).unwrap());
        assert!(s.contains("//!SIZE 2 2 2"));
        // lut3d scales by the range and never up.
        assert!(s.contains("vec3(0.5, 1.0, 1.0)"), "{s}");
        let data = s.lines().last().unwrap();
        assert_eq!(data.len(), 8 * 4 * 8);
        // The second point is red 1: little-endian 1.0, then zeros.
        assert_eq!(&data[32..48], "0000803f00000000");
    }

    #[test]
    fn mpv_log_lines_name_the_failure() {
        assert!(is_filter_failure(
            "vf",
            "Disabling filter lut because it has failed."
        ));
        assert!(!is_filter_failure(
            "vf",
            "Disabling filter p422 because it has failed."
        ));
        assert!(is_shader_failure(
            "libmpv_render",
            "fragment shader source:"
        ));
        assert!(!is_shader_failure("cplayer", "shader"));
    }

    #[test]
    fn no_path_gives_no_option() {
        assert!(options(None).is_empty());
    }
}
