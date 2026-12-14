//! A window that cannot open must say so.

/// eframe's text when the driver has no OpenGL 2. The window tests use it to tell this one
/// failure from a real one, so it must match the text of egui_glow.
pub fn is_no_opengl(error: &str) -> bool {
    error.to_ascii_lowercase().contains("requires opengl 2")
}

#[cfg(test)]
mod tests {
    use super::*;

    // The text that GitHub's windows-latest runner (GDI OpenGL 1.1) gave.
    #[test]
    fn no_opengl_is_told_from_other_failures() {
        assert!(is_no_opengl("egui_glow: OpenGL: egui_glow requires opengl 2.0+."));
        assert!(is_no_opengl("OpenGL: egui_glow requires OpenGL 2.0+."));
        assert!(!is_no_opengl("failed to create the context"));
    }
}
