//! 3D LUTs for the picture: the .cube parser, the built-in log to Rec.709 transforms, and the
//! state that keeps the old LUT when a new one fails. Pure code, so it runs in the fast group.

use std::path::{Path, PathBuf};

/// The domain of a file that gives none.
const UNIT_DOMAIN: [[f32; 3]; 2] = [[0.0; 3], [1.0; 3]];

/// The size limits of a 3D table. 2 is the smallest cube, 256 the largest that mpv takes.
pub const MIN_SIZE: usize = 2;
pub const MAX_SIZE: usize = 256;

#[derive(Clone, Debug, PartialEq)]
pub struct Cube {
    pub title: Option<String>,
    pub size: usize,
    /// The input values of the first and the last point, for red, green and blue.
    pub domain: [[f32; 3]; 2],
    /// Red changes fastest, then green, then blue: the order of the file.
    pub table: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CubeError {
    MissingSize,
    BadSize(String),
    /// Rows found and rows needed.
    WrongRowCount(usize, usize),
    /// The line number, counted from 1.
    NotANumber(usize),
    BadDomain,
    Only1d,
}

impl CubeError {
    /// One short line for the operator.
    pub fn reason(&self) -> String {
        match self {
            CubeError::MissingSize => "No LUT_3D_SIZE line.".into(),
            CubeError::BadSize(s) => format!("LUT_3D_SIZE {s} is not {MIN_SIZE} to {MAX_SIZE}."),
            CubeError::WrongRowCount(found, need) => {
                format!("The table has {found} rows. It needs {need}.")
            }
            CubeError::NotANumber(line) => format!("Line {line} is not three numbers."),
            CubeError::BadDomain => "The input range is not valid.".into(),
            CubeError::Only1d => "A 1D LUT is not supported.".into(),
        }
    }
}

/// `N` finite numbers and nothing more.
fn numbers<const N: usize>(text: &str) -> Option<[f32; N]> {
    let mut parts = text.split_whitespace();
    let mut out = [0.0f32; N];
    for v in &mut out {
        *v = parts.next()?.parse().ok().filter(|v: &f32| v.is_finite())?;
    }
    parts.next().is_none().then_some(out)
}

pub fn parse_cube(text: &str) -> Result<Cube, CubeError> {
    // Windows editors put a byte order mark first.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut domain = UNIT_DOMAIN;
    let mut title = None;
    let mut size: Option<usize> = None;
    let mut table: Vec<[f32; 3]> = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let first = line.chars().next().unwrap_or(' ');
        if first.is_ascii_digit() || matches!(first, '-' | '+' | '.') {
            table.push(numbers(line).ok_or(CubeError::NotANumber(i + 1))?);
            continue;
        }
        let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match key {
            "TITLE" => title = Some(rest.trim().trim_matches('"').to_owned()),
            "LUT_3D_SIZE" => {
                let n = rest.trim();
                size = Some(
                    n.parse::<usize>()
                        .ok()
                        .filter(|n| (MIN_SIZE..=MAX_SIZE).contains(n))
                        .ok_or_else(|| CubeError::BadSize(n.to_owned()))?,
                );
            }
            "LUT_1D_SIZE" => return Err(CubeError::Only1d),
            "DOMAIN_MIN" => domain[0] = numbers(rest).ok_or(CubeError::BadDomain)?,
            "DOMAIN_MAX" => domain[1] = numbers(rest).ok_or(CubeError::BadDomain)?,
            "LUT_3D_INPUT_RANGE" => {
                let [min, max] = numbers(rest).ok_or(CubeError::BadDomain)?;
                domain = [[min; 3], [max; 3]];
            }
            // The keywords of other writers do not change the table.
            _ if key
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') => {}
            // Text that is not a keyword and not a number is a damaged row.
            _ => return Err(CubeError::NotANumber(i + 1)),
        }
    }
    let size = size.ok_or(CubeError::MissingSize)?;
    if (0..3).any(|i| domain[0][i] >= domain[1][i]) {
        return Err(CubeError::BadDomain);
    }
    let need = size * size * size;
    if table.len() != need {
        return Err(CubeError::WrongRowCount(table.len(), need));
    }
    Ok(Cube {
        title,
        size,
        domain,
        table,
    })
}

impl Cube {
    /// The text of a .cube file, in the form that FFmpeg's `lut3d` filter reads: the domain comes
    /// after the size, and there is no other keyword.
    pub fn to_text(&self) -> String {
        use std::fmt::Write;
        let mut out = String::with_capacity(self.table.len() * 24 + 64);
        if let Some(t) = &self.title {
            let _ = writeln!(out, "TITLE \"{t}\"");
        }
        let _ = writeln!(out, "LUT_3D_SIZE {}", self.size);
        if self.domain != UNIT_DOMAIN {
            for (key, [r, g, b]) in ["DOMAIN_MIN", "DOMAIN_MAX"].iter().zip(&self.domain) {
                let _ = writeln!(out, "{key} {r} {g} {b}");
            }
        }
        for [r, g, b] in &self.table {
            let _ = writeln!(out, "{r} {g} {b}");
        }
        out
    }
}

/// The built-in transforms: a camera log curve to Rec.709. The curve only: the primaries stay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Transform {
    SLog3,
    LogC3,
    VLog,
    CLog3,
}

impl Transform {
    pub const ALL: [Transform; 4] = [
        Transform::SLog3,
        Transform::LogC3,
        Transform::VLog,
        Transform::CLog3,
    ];

    /// The word in the settings file.
    pub fn id(self) -> &'static str {
        match self {
            Transform::SLog3 => "slog3",
            Transform::LogC3 => "logc3",
            Transform::VLog => "vlog",
            Transform::CLog3 => "clog3",
        }
    }

    pub fn from_id(id: &str) -> Option<Transform> {
        Transform::ALL.into_iter().find(|t| t.id() == id)
    }

    /// Scene-linear light (0.18 is mid grey) from the camera code value, 0 to 1. The constants are
    /// the ones in each maker's published log curve document.
    pub fn decode(self, code: f32) -> f32 {
        let y = f64::from(code);
        let x = match self {
            // Sony S-Log3: the toe is linear below code 171.2102946929 of 1023.
            Transform::SLog3 => {
                if y >= 171.210_294_692_9 / 1023.0 {
                    10f64.powf((y * 1023.0 - 420.0) / 261.5) * (0.18 + 0.01) - 0.01
                } else {
                    (y * 1023.0 - 95.0) * 0.011_25 / (171.210_294_692_9 - 95.0)
                }
            }
            // ARRI LogC3, EI 800.
            Transform::LogC3 => {
                let (cut, a, b, c, d, e, f) = LOGC3;
                if y > e * cut + f {
                    (10f64.powf((y - d) / c) - b) / a
                } else {
                    (y - f) / e
                }
            }
            // Panasonic V-Log.
            Transform::VLog => {
                if y >= 0.181 {
                    10f64.powf((y - 0.598_206) / 0.241_514) - 0.008_73
                } else {
                    (y - 0.125) / 5.6
                }
            }
            // Canon Log 3. Its formula gives light with 1.0 as 90% reflectance.
            Transform::CLog3 => {
                let light = if y < 0.097_465_47 {
                    -(10f64.powf((0.127_839_01 - y) / 0.367_268_45) - 1.0) / 14.983_25
                } else if y <= 0.152_778_89 {
                    (y - 0.125_122_19) / 1.975_479_8
                } else {
                    (10f64.powf((y - 0.122_405_37) / 0.367_268_45) - 1.0) / 14.983_25
                };
                light * CLOG3_WHITE
            }
        };
        x as f32
    }

    /// The camera code value of scene-linear light.
    pub fn encode(self, linear: f32) -> f32 {
        let x = f64::from(linear);
        let y = match self {
            Transform::SLog3 => {
                if x >= 0.011_25 {
                    (420.0 + ((x + 0.01) / (0.18 + 0.01)).log10() * 261.5) / 1023.0
                } else {
                    (x * (171.210_294_692_9 - 95.0) / 0.011_25 + 95.0) / 1023.0
                }
            }
            Transform::LogC3 => {
                let (cut, a, b, c, d, e, f) = LOGC3;
                if x > cut {
                    c * (a * x + b).log10() + d
                } else {
                    e * x + f
                }
            }
            Transform::VLog => {
                if x >= 0.01 {
                    0.241_514 * (x + 0.008_73).log10() + 0.598_206
                } else {
                    5.6 * x + 0.125
                }
            }
            Transform::CLog3 => {
                let x = x / CLOG3_WHITE;
                if x < -0.014 {
                    -0.367_268_45 * (1.0 - 14.983_25 * x).log10() + 0.127_839_01
                } else if x <= 0.014 {
                    1.975_479_8 * x + 0.125_122_19
                } else {
                    0.367_268_45 * (14.983_25 * x + 1.0).log10() + 0.122_405_37
                }
            }
        };
        y as f32
    }

    /// Camera code value in, Rec.709 code value out.
    pub fn apply(self, code: f32) -> f32 {
        rec709_oetf(self.decode(code)).clamp(0.0, 1.0)
    }

    /// The table that `apply` makes, `size` points on each side.
    pub fn cube(self, size: usize) -> Cube {
        let size = size.clamp(MIN_SIZE, MAX_SIZE);
        let step = 1.0 / (size - 1) as f32;
        let mut table = Vec::with_capacity(size * size * size);
        for b in 0..size {
            for g in 0..size {
                for r in 0..size {
                    table.push([
                        self.apply(r as f32 * step),
                        self.apply(g as f32 * step),
                        self.apply(b as f32 * step),
                    ]);
                }
            }
        }
        Cube {
            title: Some(format!("{} to Rec.709", self.id())),
            size,
            domain: UNIT_DOMAIN,
            table,
        }
    }
}

/// The reflectance that Canon Log 3 counts as 1.0.
const CLOG3_WHITE: f64 = 0.9;

/// cut, a, b, c, d, e, f of ARRI LogC3 at EI 800.
const LOGC3: (f64, f64, f64, f64, f64, f64, f64) = (
    0.010_591, 5.555_556, 0.052_272, 0.247_190, 0.385_537, 5.367_655, 0.092_809,
);

/// ITU-R BT.709 opto-electronic transfer, scene light 0 to 1 in, code value 0 to 1 out.
fn rec709_oetf(l: f32) -> f32 {
    let l = l.max(0.0);
    if l < 0.018 {
        4.5 * l
    } else {
        1.099 * l.powf(0.45) - 0.099
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum LutSource {
    File(PathBuf),
    Builtin(Transform),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ActiveLut {
    pub source: LutSource,
    /// The file name without its folder, or the transform's id.
    pub name: String,
}

/// The LUT in use and the last fault. A failed load changes nothing but the fault.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LutState {
    active: Option<ActiveLut>,
    fault: Option<String>,
}

impl LutState {
    pub fn active(&self) -> Option<&ActiveLut> {
        self.active.as_ref()
    }
    pub fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }
    /// Parses `text`. A bad file leaves the active LUT as it is and sets the fault.
    pub fn load_file(&mut self, path: &Path, text: &str) -> Result<Cube, CubeError> {
        match parse_cube(text) {
            Ok(cube) => {
                let name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                self.active = Some(ActiveLut {
                    source: LutSource::File(path.to_path_buf()),
                    name,
                });
                self.fault = None;
                Ok(cube)
            }
            Err(e) => {
                self.fault = Some(e.reason());
                Err(e)
            }
        }
    }

    /// The file could not be read.
    pub fn fail(&mut self, reason: String) {
        self.fault = Some(reason);
    }

    pub fn select(&mut self, t: Transform) {
        self.active = Some(ActiveLut {
            source: LutSource::Builtin(t),
            name: t.id().to_owned(),
        });
        self.fault = None;
    }

    pub fn clear(&mut self) {
        self.active = None;
        self.fault = None;
    }
}
