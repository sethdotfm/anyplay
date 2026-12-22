//! The caption selector in the top bar: OFF, each caption track and OPEN CAPTION FILE (SPEC 7.18).

use crate::action::Action;
use crate::labels;
use crate::model::{CaptionTrackView, CaptionsView, Field, Session, ViewModel};
use crate::shell::Cx;
use crate::widgets::button::{Size, caret_button, caret_width};
use crate::widgets::menu::{Item, Menu};
use egui::{Rect, Ui};

/// The selector shows for a file with caption tracks that has a picture.
pub fn shows(vm: &ViewModel) -> bool {
    vm.session == Session::File
        && !vm.tabs.video.captions.tracks.is_empty()
        && vm.picture.error.is_none()
}

/// The position of the track that shows, or `None` for OFF.
fn chosen(view: &CaptionsView) -> Option<usize> {
    view.tracks
        .iter()
        .position(|t| view.show && view.selected == Some(t.id))
}

fn face(chosen: Option<usize>) -> String {
    chosen.map_or_else(
        || labels::CAPTIONS_OFF.to_owned(),
        |i| labels::captions_number(i + 1),
    )
}

/// Wide enough for every choice, so the button does not move when the C key changes it.
pub fn width(ui: &Ui, vm: &ViewModel) -> f32 {
    let last = vm.tabs.video.captions.tracks.len().checked_sub(1);
    caret_width(ui, &face(None)).max(caret_width(ui, &face(last)))
}

/// `None` with no known language: the VIDEO tab has that caution.
fn language(track: &CaptionTrackView) -> Option<&str> {
    track
        .rows
        .iter()
        .find(|r| r.name == labels::LANGUAGE)
        .and_then(|r| match &r.value {
            Field::Header(v) if v != labels::UNDEFINED => Some(v.as_str()),
            _ => None,
        })
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let view = &cx.vm.tabs.video.captions;
    let chosen = chosen(view);
    // Latched while captions are on the picture, as KEY and SPLIT are: they change what the
    // operator checks, and that is a state, not a caution.
    let lit = chosen.is_some() || cx.view.caption_menu;
    if caret_button(ui, rect, &face(chosen), lit, None) {
        cx.view.caption_menu = !cx.view.caption_menu;
    }
    if !cx.view.caption_menu {
        return;
    }
    let mut items = vec![Item::new(labels::OFF)];
    items.extend(view.tracks.iter().map(|t| match language(t) {
        Some(l) => Item::new(&t.heading).detail(l),
        None => Item::new(&t.heading),
    }));
    items.push(Item::new(labels::OPEN_CAPTION_FILE));
    let out = Menu::new(ui.scope_id().with("caption_menu"), rect)
        .size(Size::Compact)
        .items(items)
        .selected(Some(chosen.map_or(0, |i| i + 1)))
        .show(ui);
    if let Some(i) = out.chosen {
        cx.actions.push(match i.checked_sub(1) {
            None => Action::ShowCaptions(false),
            Some(t) => view.tracks.get(t).map_or(Action::OpenCaptionsDialog, |t| {
                Action::SelectCaptionTrack(t.id)
            }),
        });
    }
    if out.chosen.is_some() || out.dismissed {
        cx.view.caption_menu = false;
    }
}
