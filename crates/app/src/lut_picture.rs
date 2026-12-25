//! The LUT on one player's picture: which form mpv runs, and what mpv said about it (ADR 0012).

use anyplay_player::{Core, lut};
use anyplay_ui::model::LutStatus;
use std::path::{Path, PathBuf};

const FILTER_FAILED: &str = "The filter did not take the LUT.";
const SHADER_FAILED: &str = "The GPU did not run the LUT.";

pub struct LutPicture {
    cube: PathBuf,
    /// The shader in use. `None` while the filter has the LUT.
    shader: Option<PathBuf>,
    fault: Option<String>,
    /// The filter is from the core's options, so it meets the first frame of the file.
    at_open: bool,
    /// The filter failed on that frame, and mpv went on to the next one.
    lost_frame: bool,
}

impl LutPicture {
    /// For a core that has the filter from its options.
    pub fn started(cube: &Path) -> Self {
        Self {
            cube: cube.to_path_buf(),
            shader: None,
            fault: None,
            at_open: true,
            lost_frame: false,
        }
    }

    /// True once, when a paused open must go back to its first frame.
    pub fn take_lost_frame(&mut self) -> bool {
        std::mem::take(&mut self.lost_frame)
    }

    /// Puts the LUT on a running core. `matrix` is that of the picture, when it is known. A
    /// filter change needs the frame again, so a picture that mpv cannot seek takes the shader.
    pub fn set(core: &Core, cube: &Path, matrix: Option<&str>, seekable: bool) -> Self {
        let mut p = Self::started(cube);
        p.at_open = false;
        if !seekable || matrix.is_some_and(|m| !lut::filter_takes(m)) {
            p.use_shader(core);
        } else if lut::apply(core, Some(cube)).is_err() {
            p.fault = Some(FILTER_FAILED.into());
        }
        p
    }

    /// The same LUT, put on the core once more.
    pub fn again(&self, core: &Core, seekable: bool) -> Self {
        Self::set(core, &self.cube, None, seekable)
    }

    fn use_shader(&mut self, core: &Core) {
        match lut::apply_shader(core, &self.cube) {
            Ok(file) => self.shader = Some(file),
            Err(reason) => self.fault = Some(reason),
        }
    }

    fn filtering(&self) -> bool {
        self.shader.is_none() && self.fault.is_none()
    }

    /// Leaves the filter for the shader when the scaler cannot convert this picture.
    pub fn on_matrix(&mut self, core: &Core, matrix: &str) {
        if self.filtering() && !lut::filter_takes(matrix) {
            self.use_shader(core);
        }
    }

    /// Leaves the shader for the filter when an override gave the picture a matrix that the
    /// scaler converts. The two forms differ at the edges of a 4:2:0 picture (ADR 0012).
    pub fn back_to_filter(&mut self, core: &Core, matrix: &str) {
        if self.shader.is_some() && lut::filter_takes(matrix) {
            *self = Self::set(core, &self.cube, Some(matrix), true);
        }
    }

    pub fn on_log(&mut self, core: &Core, prefix: &str, text: &str) {
        if lut::is_filter_failure(prefix, text) {
            self.lost_frame = std::mem::take(&mut self.at_open);
            if self.filtering() {
                self.use_shader(core);
            }
        } else if self.shader.is_some()
            && self.fault.is_none()
            && lut::is_shader_failure(prefix, text)
        {
            // The plain picture, not what a broken render pass leaves.
            lut::clear(core);
            self.fault = Some(SHADER_FAILED.into());
        }
    }

    pub fn status(&self) -> LutStatus {
        match &self.fault {
            Some(reason) => LutStatus::Fault(reason.clone()),
            None => LutStatus::Applied,
        }
    }
}

impl Drop for LutPicture {
    fn drop(&mut self) {
        if let Some(file) = &self.shader {
            let _ = std::fs::remove_file(file);
        }
    }
}
