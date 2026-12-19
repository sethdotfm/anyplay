//! The error text in the picture area for the Failed state (SPEC 7.14, 9).

use crate::labels;
use crate::model::FaultKind;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::font;
use egui::{Color32, FontId, Pos2, Rect, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
}

impl Os {
    #[cfg(target_os = "macos")]
    pub fn current() -> Self {
        Os::Mac
    }

    #[cfg(not(target_os = "macos"))]
    pub fn current() -> Self {
        Os::Windows
    }
}

/// Where the system setting is, for the two permission states. Other states have no such help.
pub fn permission_help(kind: &FaultKind, os: Os) -> Option<&'static str> {
    match (kind, os) {
        (FaultKind::NoCameraPermission, Os::Mac) => Some(labels::HELP_CAMERA_MAC),
        (FaultKind::NoCameraPermission, Os::Windows) => Some(labels::HELP_CAMERA_WINDOWS),
        (FaultKind::NoAudioInputPermission, Os::Mac) => Some(labels::HELP_AUDIO_INPUT_MAC),
        (FaultKind::NoAudioInputPermission, Os::Windows) => Some(labels::HELP_AUDIO_INPUT_WINDOWS),
        _ => None,
    }
}

/// The label in the warning color over one line of reason, centered, and the permission help
/// for the current OS when the state has one.
pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let Some((fault, reason)) = &cx.vm.picture.error else {
        return;
    };
    let label = fault.label();
    let help = permission_help(&fault.kind, Os::current()).or(cx.vm.picture.error_help.as_deref());
    let mut lines: Vec<(&str, FontId, Color32)> = vec![(
        label.as_str(),
        scaled(&theme::LABEL, theme::ERROR_LABEL_SCALE),
        theme::now().status_error,
    )];
    if !reason.is_empty() {
        lines.push((reason, font(&theme::BODY), theme::now().text_muted));
    }
    if let Some(help) = help {
        lines.push((help, font(&theme::BODY), theme::now().text_muted));
    }
    let galleys: Vec<_> = lines
        .iter()
        .map(|(t, font_id, color)| {
            ui.painter()
                .layout_no_wrap((*t).to_owned(), font_id.clone(), *color)
        })
        .collect();
    let total: f32 = galleys.iter().map(|g| g.size().y).sum::<f32>()
        + theme::SPACE_4 * (galleys.len() - 1) as f32;
    let mut y = rect.center().y - total / 2.0;
    for galley in galleys {
        let size = galley.size();
        let color = galley.job.sections[0].format.color;
        ui.painter()
            .galley(Pos2::new(rect.center().x - size.x / 2.0, y), galley, color);
        y += size.y + theme::SPACE_4;
    }
}

/// The token's font at a multiple of its size.
fn scaled(token: &theme::TextToken, factor: f32) -> FontId {
    let base = font(token);
    FontId::new(base.size * factor, base.family)
}
