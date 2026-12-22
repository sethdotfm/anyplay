//! Captions (SPEC 7.18): the sidecar finder, the settings as mpv options, the show and track state
//! that the keys and the CAPTIONS section change, and the section's rows.

use anyplay_probe::{CaptionFormat, CaptionTrack, CueScan, Language, PacketScan, language};
use anyplay_ui::labels;
use anyplay_ui::model::{
    CaptionPosition, CaptionRow, CaptionSettings, CaptionTrackView, CaptionsView, FactTag, Field,
};
use std::path::{Path, PathBuf};

/// Sidecar extensions in load order: the first one found is track 1 of the sidecars.
pub const SIDECAR_EXTENSIONS: [&str; 4] = ["srt", "vtt", "ass", "scc"];

/// Title safe: POSITION TOP and BOTTOM keep the text 5% in from each edge. mpv scales the margins
/// as if the picture were 720 lines high, so 5% is 36 down and 64 across at 16:9.
pub const TITLE_SAFE_FRACTION: f64 = 0.05;
const MPV_SCALED_HEIGHT: f64 = 720.0;
const MPV_SCALED_WIDTH: f64 = 1280.0;
/// mpv's own outline width, in scaled pixels.
const OUTLINE_SIZE: &str = "1.65";
/// Room between the text and the edge of its box, in scaled pixels.
const BOX_PADDING: &str = "8";
/// The face of the cue list, so the two read alike. Bundled, so no system font lookup.
pub const CAPTION_FONT: &str = "Unifont";
const FONT_FILE: &str = "Unifont.otf";

/// The caption files next to `media` with the same base name, in `SIDECAR_EXTENSIONS` order.
/// The extension matches in any case; a different name or kind is not a sidecar.
pub fn sidecars(media: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(stem)) = (media.parent(), media.file_stem()) else {
        return Vec::new();
    };
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(usize, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.file_stem() == Some(stem) && p.as_path() != media)
        .filter_map(|p| {
            let ext = p.extension()?.to_string_lossy().to_ascii_lowercase();
            let rank = SIDECAR_EXTENSIONS.iter().position(|e| *e == ext)?;
            Some((rank, p))
        })
        // The stat runs on the UI thread, so only for the few names that match.
        .filter(|(_, p)| p.is_file())
        .collect();
    found.sort();
    found.into_iter().map(|(_, p)| p).collect()
}

fn hex(c: eframe::egui::Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// mpv colors with alpha are `#AARRGGBB`.
fn hex_alpha(c: eframe::egui::Color32, alpha: u8) -> String {
    format!("#{alpha:02X}{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// The CAPTIONS settings as mpv options, in the order they are set. One pure function, so a
/// test checks it without libmpv. No `sub-visibility`: `CaptionState` owns it, and a style change
/// must not undo the C key. `fonts_dir` holds the caption font, when it could be written.
pub fn mpv_options(s: &CaptionSettings, fonts_dir: Option<&Path>) -> Vec<(String, String)> {
    let mut o: Vec<(String, String)> = Vec::new();
    let mut set = |k: &str, v: String| o.push((k.to_owned(), v));
    if let Some(dir) = fonts_dir {
        set("sub-fonts-dir", dir.to_string_lossy().into_owned());
    }
    set("sub-font", CAPTION_FONT.into());
    // Size and style are for plain text; ASS keeps its own unless a POSITION forces it.
    set("sub-scale", format!("{}", s.size.scale()));
    set("sub-color", hex(s.text_color()));
    set(
        "sub-border-style",
        if s.box_on {
            "background-box"
        } else {
            "outline-and-shadow"
        }
        .into(),
    );
    set(
        "sub-back-color",
        hex_alpha(anyplay_ui::theme::AP_CAPTION_BOX, s.box_alpha()),
    );
    set("sub-outline-color", hex(anyplay_ui::theme::AP_CAPTION_BOX));
    set(
        "sub-outline-size",
        if s.outline { OUTLINE_SIZE } else { "0" }.into(),
    );
    // With `background-box`, mpv takes the padding of the box from the shadow offset.
    set(
        "sub-shadow-offset",
        if s.box_on { BOX_PADDING } else { "0" }.into(),
    );
    let margin_y = (MPV_SCALED_HEIGHT * TITLE_SAFE_FRACTION).round() as i64;
    let margin_x = (MPV_SCALED_WIDTH * TITLE_SAFE_FRACTION).round() as i64;
    match s.position {
        // ASS and 608/708 keep the positions that the file gives.
        CaptionPosition::File => {
            set("sub-ass-override", "yes".into());
            set("sub-align-y", "bottom".into());
        }
        CaptionPosition::Bottom | CaptionPosition::Top => {
            // `force` moves every text caption, 608/708 and ASS included.
            set("sub-ass-override", "force".into());
            let y = if s.position == CaptionPosition::Top {
                "top"
            } else {
                "bottom"
            };
            set("sub-align-y", y.into());
        }
    }
    set("sub-use-margins", "no".into());
    set("sub-margin-y", margin_y.to_string());
    set("sub-margin-x", margin_x.to_string());
    o
}

/// Writes the bundled caption font to a folder for mpv, once per run. `None` when it cannot.
pub fn fonts_dir() -> Option<PathBuf> {
    static DIR: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!(
            "anyplay-fonts-{}-{}",
            env!("CARGO_PKG_VERSION"),
            anyplay_ui::fonts::FALLBACK_OTF.len()
        ));
        let file = dir.join(FONT_FILE);
        let fresh = std::fs::metadata(&file)
            .is_ok_and(|m| m.len() == anyplay_ui::fonts::FALLBACK_OTF.len() as u64);
        if !fresh {
            std::fs::create_dir_all(&dir).ok()?;
            let tmp = dir.join(format!("{FONT_FILE}.{}", std::process::id()));
            std::fs::write(&tmp, anyplay_ui::fonts::FALLBACK_OTF).ok()?;
            std::fs::rename(&tmp, &file).ok()?;
        }
        Some(dir)
    })
    .clone()
}

/// The OPEN CAPTION FILE dialog: one caption file of a sidecar kind.
pub async fn pick() -> Option<PathBuf> {
    let file = rfd::AsyncFileDialog::new()
        .add_filter(labels::CAPTIONS_NAME, &SIDECAR_EXTENSIONS)
        .pick_file()
        .await?;
    Some(file.path().to_path_buf())
}

/// What shows: whether the captions are on and which track. The keys and the CAPTIONS section
/// change it; live mode has no caption tracks, so there every change does nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptionState {
    pub show: bool,
    pub selected: Option<u32>,
    /// mpv `sid`s in track order.
    tracks: Vec<u32>,
}

impl Default for CaptionState {
    /// A file opens with its captions on, so the operator sees that it has them.
    fn default() -> Self {
        Self {
            show: true,
            selected: None,
            tracks: Vec::new(),
        }
    }
}

impl CaptionState {
    /// The tracks that mpv reports now. A selection that went away goes to the first track.
    pub fn set_tracks(&mut self, ids: Vec<u32>) {
        if self.selected.is_none_or(|s| !ids.contains(&s)) {
            self.selected = ids.first().copied();
        }
        self.tracks = ids;
    }

    pub fn tracks(&self) -> &[u32] {
        &self.tracks
    }

    /// C: show or hide.
    pub fn toggle(&mut self, live: bool) {
        if !live {
            self.show = !self.show;
        }
    }

    /// The SHOW control.
    pub fn set_show(&mut self, on: bool, live: bool) {
        if !live {
            self.show = on;
        }
    }

    /// Shift+C: the next track. After the last track the captions are OFF; from OFF, track 1.
    pub fn next(&mut self, live: bool) {
        if live || self.tracks.is_empty() {
            return;
        }
        let at = self
            .selected
            .and_then(|s| self.tracks.iter().position(|t| *t == s));
        match (self.show, at) {
            (true, Some(i)) if i + 1 < self.tracks.len() => {
                self.selected = Some(self.tracks[i + 1])
            }
            (true, Some(_)) => self.show = false,
            _ => {
                self.show = true;
                self.selected = self.tracks.first().copied();
            }
        }
    }

    /// A press on a track row. Selecting a track while OFF turns the captions ON.
    pub fn select(&mut self, sid: u32, live: bool) {
        if live || !self.tracks.contains(&sid) {
            return;
        }
        self.selected = Some(sid);
        self.show = true;
    }

    /// The `sid` for mpv and whether the captions are visible.
    pub fn mpv(&self) -> (Option<u32>, bool) {
        (self.selected, self.show && self.selected.is_some())
    }
}

/// The CC tag of the CODEC cell: the count of caption tracks, hidden at zero and in live mode.
pub fn cc_tag(tracks: &[CaptionTrack], live: bool) -> Option<FactTag> {
    if live {
        return None;
    }
    FactTag::cc(tracks.len())
}

fn language_value(tag: Option<&str>) -> CaptionRow {
    match language(tag) {
        Language::Named { code, name } => CaptionRow::new(
            labels::LANGUAGE,
            Field::Header(format!("{code}{}{name}", labels::SEPARATOR)),
        ),
        Language::Undefined => {
            CaptionRow::new(labels::LANGUAGE, Field::Header(labels::UNDEFINED.into()))
        }
        Language::UnknownCode(code) => {
            CaptionRow::new(labels::LANGUAGE, Field::Header(code)).tagged(labels::UNKNOWN_CODE)
        }
    }
}

fn on_off(on: bool) -> Field {
    Field::Header(if on { labels::ON } else { labels::OFF }.into())
}

/// Cue rows of one track. `cues` is `None` before ANALYZE FILE, or for a track the packet scan
/// cannot count (608/708 is in the video packets, a sidecar is not in the file).
/// `timecode` turns container seconds into file timecode.
fn cue_rows(
    analyzed: bool,
    cues: Option<CueScan>,
    timecode: &dyn Fn(f64) -> String,
) -> Vec<CaptionRow> {
    let not = |name| CaptionRow::new(name, Field::NotInHeader);
    let Some(c) = cues.filter(|_| analyzed) else {
        return vec![
            not(labels::CUES),
            not(labels::FIRST_CUE),
            not(labels::LAST_CUE),
        ];
    };
    let time = |t: Option<f64>| t.map_or(Field::None, |t| Field::Measured(timecode(t)));
    let count = CaptionRow::new(labels::CUES, Field::Measured(c.count.to_string()));
    vec![
        if c.count == 0 {
            count.tagged(labels::NO_CUES)
        } else {
            count
        },
        CaptionRow::new(labels::FIRST_CUE, time(c.first_secs)),
        CaptionRow::new(labels::LAST_CUE, time(c.last_secs)),
    ]
}

/// The cues of a track from the scan. A file track that the scan read but that has no packet
/// has 0 cues; 608/708 and sidecars are not counted.
fn track_cues(t: &CaptionTrack, scan: Option<&PacketScan>) -> Option<CueScan> {
    let scan = scan?;
    if t.sidecar.is_some() || t.format.is_some_and(CaptionFormat::is_embedded) {
        return None;
    }
    let stream = t.stream?;
    Some(scan.track(stream).and_then(|s| s.cues).unwrap_or(CueScan {
        count: 0,
        first_secs: None,
        last_secs: None,
    }))
}

/// The CAPTIONS section. `scan` is the last ANALYZE FILE result, `live` turns the section off.
pub fn view(
    state: &CaptionState,
    tracks: &[CaptionTrack],
    scan: Option<&PacketScan>,
    live: bool,
    timecode: &dyn Fn(f64) -> String,
) -> CaptionsView {
    if live {
        return CaptionsView::default();
    }
    let analyzed = scan.is_some();
    let views = tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let short = t
                .channel
                .clone()
                .or_else(|| t.format.map(|f| f.short().to_owned()))
                .unwrap_or_else(|| t.codec.to_uppercase());
            let format = match t.format {
                Some(f) => CaptionRow::new(labels::FORMAT, Field::Header(f.label().into())),
                None => CaptionRow::new(labels::FORMAT, Field::Header(t.codec.clone()))
                    .tagged(labels::NOT_SUPPORTED),
            };
            let mut rows = vec![format, language_value(t.language.as_deref())];
            match (t.format, &t.channel) {
                (Some(CaptionFormat::Cea708), Some(service)) => rows.push(CaptionRow::new(
                    labels::SERVICE,
                    Field::Header(service.clone()),
                )),
                (_, Some(channel)) => rows.push(CaptionRow::new(
                    labels::CHANNEL,
                    Field::Header(channel.clone()),
                )),
                _ => {}
            }
            rows.push(CaptionRow::new(
                labels::DEFAULT,
                on_off(t.disposition.default),
            ));
            rows.push(CaptionRow::new(
                labels::FORCED,
                on_off(t.disposition.forced),
            ));
            if let Some(file) = &t.sidecar {
                rows.push(CaptionRow::new(labels::SOURCE, Field::Header(file.clone())));
            }
            CaptionTrackView {
                id: t.id,
                heading: labels::caption_track_head(i + 1, &short),
                rows,
                cue_rows: cue_rows(analyzed, track_cues(t, scan), timecode),
            }
        })
        .collect();
    CaptionsView {
        show: state.show,
        tracks: views,
        selected: state.selected,
        analyzed,
        enabled: true,
    }
}

/// The header's subtitle tracks as mpv will number them (`sid` from 1 in file order), for the
/// time before mpv reports its own list.
pub fn header_as_mpv(tracks: Vec<CaptionTrack>) -> Vec<CaptionTrack> {
    tracks
        .into_iter()
        .enumerate()
        .map(|(i, t)| CaptionTrack {
            id: i as u32 + 1,
            ..t
        })
        .collect()
}
