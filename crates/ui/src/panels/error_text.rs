//! The error text in the picture area for the Failed state (SPEC 7.14, 9).

use crate::labels;
use crate::model::FaultKind;
use crate::shell::Cx;
use crate::theme;
use crate::widgets::{font, text};
use egui::{Pos2, Rect, Ui};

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
    let help = permission_help(&fault.kind, Os::current());
    let mut lines: Vec<(&str, _, _)> = vec![(label.as_str(), &theme::LABEL, theme::STATUS_ERROR)];
    if !reason.is_empty() {
        lines.push((reason, &theme::BODY, theme::TEXT_MUTED));
    }
    if let Some(help) = help {
        lines.push((help, &theme::BODY, theme::TEXT_MUTED));
    }
    let sizes: Vec<_> = lines
        .iter()
        .map(|(t, token, color)| {
            ui.painter()
                .layout_no_wrap((*t).to_owned(), font(token), *color)
                .size()
        })
        .collect();
    let total: f32 =
        sizes.iter().map(|s| s.y).sum::<f32>() + theme::SPACE_4 * (lines.len() - 1) as f32;
    let mut y = rect.center().y - total / 2.0;
    for ((t, token, color), size) in lines.into_iter().zip(sizes) {
        text(
            ui,
            Pos2::new(rect.center().x - size.x / 2.0, y),
            t,
            token,
            color,
        );
        y += size.y + theme::SPACE_4;
    }
}
