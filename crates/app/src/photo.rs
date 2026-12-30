//! A photo (SPEC 4.1): the camera facts read on a thread, and what the tabs and the fact strip
//! show of them. The picture itself is the player's (`anyplay_player::photo`).

use crate::measure::Wake;
use anyplay_photo::{PhotoError, PhotoFacts};
use anyplay_ui::labels;
use anyplay_ui::model::{FactCell, FactId, FactStrip, FactTag, FactValue, Field, MetaGroup, Row};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;

/// Reads the facts of a photo. Tests give their own.
pub type PhotoReader = Arc<dyn Fn(&Path) -> Result<PhotoFacts, PhotoError> + Send + Sync>;

pub fn system_reader() -> PhotoReader {
    Arc::new(anyplay_photo::header)
}

/// The header read of a photo, in place of the ffprobe header probe. LibRaw and libheif read
/// the header only. Nothing can stop a read, so the owner hands `into_thread` to the release.
pub struct PhotoHeader {
    rx: Receiver<Result<PhotoFacts, String>>,
    thread: Option<JoinHandle<()>>,
}

impl PhotoHeader {
    pub fn start(reader: PhotoReader, file: PathBuf, wake: Option<Wake>) -> Self {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("anyplay-photo-header".into())
            .spawn(move || {
                let _ = tx.send(reader(&file).map_err(|e| e.to_string()));
                if let Some(w) = wake {
                    w();
                }
            })
            .ok();
        Self { rx, thread }
    }

    pub fn poll(&mut self) -> Option<Result<PhotoFacts, String>> {
        self.rx.try_recv().ok()
    }

    /// The thread that holds the file until its read ends.
    pub fn into_thread(self) -> Option<JoinHandle<()>> {
        self.thread
    }
}

/// The facts in the FILE tab's order, each with its text or `None`.
fn values(f: &PhotoFacts) -> [(&'static str, Option<String>); 10] {
    [
        (labels::MAKE, f.make.clone()),
        (labels::MODEL, f.model.clone()),
        (labels::LENS, f.lens.clone()),
        (labels::ISO, f.iso.map(|v| v.to_string())),
        (
            labels::SHUTTER,
            f.shutter_s.map(anyplay_photo::shutter_text),
        ),
        (
            labels::APERTURE,
            f.aperture.map(anyplay_photo::aperture_text),
        ),
        (
            labels::FOCAL_LENGTH,
            f.focal_mm.map(anyplay_photo::focal_text),
        ),
        (labels::CAPTURE_TIME, f.capture_time.clone()),
        (
            labels::RAW_SIZE,
            f.raw_size.map(|(w, h)| anyplay_photo::size_text(w, h)),
        ),
        (
            labels::BIT_DEPTH,
            f.bit_depth.map(anyplay_photo::bit_depth_text),
        ),
    ]
}

/// The PHOTO group of the FILE tab. A missing value is NOT IN HEADER.
pub fn file_rows(f: &PhotoFacts) -> Vec<Row> {
    values(f)
        .into_iter()
        .map(|(name, v)| Row::new(name, v.map_or(Field::NotInHeader, Field::Header)))
        .collect()
}

/// The PHOTO group of the METADATA tab: only the values that the file gives.
pub fn meta_group(f: &PhotoFacts) -> MetaGroup {
    MetaGroup {
        section: labels::PHOTO.into(),
        name: String::new(),
        tags: values(f)
            .into_iter()
            .filter_map(|(name, v)| Some((name.to_owned(), v?)))
            .collect(),
    }
}

/// The strip of a photo: format, developed size and color, STILL, and grey dashes for rate,
/// scan and bit rate.
pub fn fact_strip(f: &PhotoFacts) -> FactStrip {
    let cell = |id, value| FactCell {
        id,
        value,
        tags: Vec::new(),
    };
    let text = |s: String| FactValue::Text(s);
    let (w, h) = f.size;
    FactStrip {
        cells: vec![
            cell(FactId::Codec, text(f.kind.name().to_owned())),
            cell(FactId::FrameSize, text(anyplay_photo::size_text(w, h))),
            cell(FactId::FrameRate, FactValue::NoHeader),
            cell(FactId::Scan, FactValue::NoHeader),
            FactCell {
                id: FactId::Color,
                value: text(f.color.text()),
                tags: f
                    .color
                    .assumed
                    .then(|| FactTag::new(labels::ASSUMED))
                    .into_iter()
                    .collect(),
            },
            cell(FactId::Audio, text(labels::NO_AUDIO.to_owned())),
            cell(FactId::Duration, text(labels::STILL.to_owned())),
            cell(FactId::BitRate, FactValue::NoHeader),
        ],
    }
}

/// Puts the facts of a photo into the tabs and the strip. The ffprobe rows stay empty: no
/// header probe ran.
pub fn fill_view(tabs: &mut anyplay_ui::model::Tabs, strip: &mut FactStrip, f: &PhotoFacts) {
    tabs.file.photo = file_rows(f);
    tabs.metadata.groups.insert(0, meta_group(f));
    *strip = fact_strip(f);
}
