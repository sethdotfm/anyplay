//! Picture geometry from the header: pixel and display aspect, field order, and the active
//! picture area that `cropdetect` finds. Pure functions, so a test needs no tool.

use crate::model::{Rational, VideoInfo};

/// A header DAR and the frame size with the SAR may differ by this fraction (rounded tags).
const ASPECT_TOLERANCE: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldOrder {
    Progressive,
    TopFirst,
    BottomFirst,
    /// The header gives a value that is not one of the three, or says "unknown".
    Unknown,
}

impl FieldOrder {
    /// A header with no field order counts as progressive, as the SCAN row does.
    pub fn from_tag(tag: Option<&str>) -> Self {
        match tag {
            None | Some("progressive") => Self::Progressive,
            Some("tt") => Self::TopFirst,
            Some("bb") => Self::BottomFirst,
            Some(_) => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    pub sar: Option<Rational>,
    pub dar: Option<Rational>,
    pub field_order: FieldOrder,
    /// Width over height of the picture on screen: the frame size with the SAR applied.
    pub display_aspect: f64,
}

/// The aspect on screen. A missing or zero SAR means square pixels.
pub fn display_aspect(width: u32, height: u32, sar: Option<Rational>) -> Option<f64> {
    if width == 0 || height == 0 {
        return None;
    }
    let sar = sar.filter(|s| s.num > 0).map_or(1.0, Rational::as_f64);
    Some(f64::from(width) / f64::from(height) * sar)
}

pub fn geometry(v: &VideoInfo) -> Option<Geometry> {
    let (width, height) = (v.width?, v.height?);
    Some(Geometry {
        width,
        height,
        sar: v.sample_aspect_ratio,
        dar: v.display_aspect_ratio,
        field_order: FieldOrder::from_tag(v.field_order.as_deref()),
        display_aspect: display_aspect(width, height, v.sample_aspect_ratio)?,
    })
}

/// The header DAR and the one that the frame size and SAR give disagree.
pub fn aspect_conflict(v: &VideoInfo) -> bool {
    let Some(g) = geometry(v) else { return false };
    let Some(dar) = g.dar.filter(|d| d.num > 0) else {
        return false;
    };
    (dar.as_f64() - g.display_aspect).abs() / g.display_aspect > ASPECT_TOLERANCE
}

/// Two known orders that differ. An order that one side does not give is no conflict.
pub fn field_order_conflict(header: FieldOrder, observed: FieldOrder) -> bool {
    header != FieldOrder::Unknown && observed != FieldOrder::Unknown && header != observed
}

/// The active picture area in frame pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropRect {
    pub width: u32,
    pub height: u32,
    pub x: u32,
    pub y: u32,
}

/// The black bars around a `CropRect`, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bars {
    pub left: u32,
    pub right: u32,
    pub top: u32,
    pub bottom: u32,
}

impl Bars {
    pub fn is_none(self) -> bool {
        self.left + self.right + self.top + self.bottom == 0
    }
}

pub fn bars(frame_w: u32, frame_h: u32, r: CropRect) -> Bars {
    Bars {
        left: r.x,
        right: frame_w.saturating_sub(r.x + r.width),
        top: r.y,
        bottom: frame_h.saturating_sub(r.y + r.height),
    }
}

/// The union of the `bbox` boxes in `metadata=print` output: each frame gives the box of its
/// pixels above the limit, so the union is the widest picture over the frames. `None` when every
/// frame was black.
pub fn parse_bbox(text: &str) -> Option<CropRect> {
    // x1, x2, y1, y2: inclusive pixel edges.
    let mut union: Option<[u32; 4]> = None;
    let mut frame = [None; 4];
    for line in text.lines() {
        let Some((key, val)) = line
            .trim()
            .strip_prefix("lavfi.bbox.")
            .and_then(|v| v.split_once('='))
        else {
            continue;
        };
        let Ok(val) = val.trim().parse::<u32>() else {
            continue;
        };
        let i = match key {
            "x1" => 0,
            "x2" => 1,
            "y1" => 2,
            "y2" => 3,
            _ => continue,
        };
        frame[i] = Some(val);
        if let [Some(x1), Some(x2), Some(y1), Some(y2)] = frame {
            union = Some(union.map_or([x1, x2, y1, y2], |u| {
                [u[0].min(x1), u[1].max(x2), u[2].min(y1), u[3].max(y2)]
            }));
            frame = [None; 4];
        }
    }
    union.map(|[x1, x2, y1, y2]| CropRect {
        width: x2.saturating_sub(x1) + 1,
        height: y2.saturating_sub(y1) + 1,
        x: x1,
        y: y1,
    })
}

/// The last rectangle in `cropdetect` output: the `metadata=print` keys or the log line
/// `crop=W:H:X:Y`. The filter keeps the widest box over the frames, so the last one is the result.
pub fn parse_cropdetect(text: &str) -> Option<CropRect> {
    let (mut w, mut h, mut x, mut y) = (None, None, None, None);
    let mut last = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.rsplit_once("crop=").map(|(_, r)| r) {
            let n: Vec<u32> = rest
                .split(|c: char| !c.is_ascii_digit())
                .take(4)
                .filter_map(|p| p.parse().ok())
                .collect();
            if let [width, height, x, y] = n[..] {
                last = Some(CropRect {
                    width,
                    height,
                    x,
                    y,
                });
            }
        } else if let Some(v) = line.strip_prefix("lavfi.cropdetect.") {
            let Some((key, val)) = v.split_once('=') else {
                continue;
            };
            let Ok(val) = val.trim().parse::<u32>() else {
                continue;
            };
            match key {
                "w" => w = Some(val),
                "h" => h = Some(val),
                "x" => x = Some(val),
                "y" => y = Some(val),
                _ => {}
            }
            // `y` is the last key of a frame, so the four are complete here.
            if key == "y"
                && let (Some(width), Some(height), Some(x), Some(y)) = (w, h, x, y)
            {
                last = Some(CropRect {
                    width,
                    height,
                    x,
                    y,
                });
            }
        }
    }
    last
}
