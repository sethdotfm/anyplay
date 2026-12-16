//! The displayed frame, as 8-bit RGB, for the scopes. The frame is drawn by mpv's software
//! renderer at scope size, so the picture is already scaled and carries the LUT filter and the
//! color conversion that the operator sees. Only a context made with `RenderContext::new_sw`
//! can give it: mpv allows one render context for each core.

use crate::core::Error;
use crate::render::{RenderContext, SwFormat};

/// RGB8 pixels, row by row, with no padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeFrame {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// Drops the unused byte of each pixel and the padding at the end of each row.
/// A buffer shorter than `stride * height` gives `None`.
pub fn rgb_from_sw(
    buf: &[u8],
    width: usize,
    height: usize,
    stride: usize,
    format: SwFormat,
) -> Option<Vec<u8>> {
    if width == 0
        || height == 0
        || stride < width * 4
        || buf.len() < stride * (height - 1) + width * 4
    {
        return None;
    }
    let mut rgb = Vec::with_capacity(width * height * 3);
    for row in 0..height {
        let line = &buf[row * stride..row * stride + width * 4];
        for px in line.as_chunks::<4>().0 {
            match format {
                SwFormat::Rgb0 => rgb.extend_from_slice(&px[..3]),
                SwFormat::Bgr0 => rgb.extend_from_slice(&[px[2], px[1], px[0]]),
            }
        }
    }
    Some(rgb)
}

impl RenderContext {
    /// Draws the current frame at `width` by `height` and returns it as RGB8. The caller picks
    /// a size of at most 480 x 270 with the picture's aspect, so the read costs little.
    pub fn scope_frame(&self, width: usize, height: usize) -> Result<ScopeFrame, Error> {
        let stride = width * 4;
        let mut buf = vec![0u8; stride * height];
        self.render_sw(&mut buf, width, height, stride, SwFormat::Rgb0)?;
        let rgb = rgb_from_sw(&buf, width, height, stride, SwFormat::Rgb0)
            .ok_or_else(|| Error::BadString("scope frame size".into()))?;
        Ok(ScopeFrame { width, height, rgb })
    }
}
