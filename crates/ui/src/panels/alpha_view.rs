//! The FILL / KEY / SPLIT switch in the top bar, the A key, the notice that names the view in
//! fullscreen, and where each view puts the picture (SPEC 7.15).

use crate::action::Action;
use crate::labels;
use crate::model::{AlphaView, Session, ViewModel};
use crate::shell::Cx;
use crate::theme;
use crate::widgets::segment::Segments;
use crate::widgets::{at, border, font};
use egui::{Align2, Area, Id, Key, Order, Rect, Ui, pos2, vec2};

/// Seconds the fullscreen notice stays after the A key.
const NOTICE_S: f64 = 2.0;

/// The switch shows for a track with alpha that has a picture.
pub fn switch_shows(vm: &ViewModel) -> bool {
    vm.session != Session::Empty && vm.picture.alpha && vm.picture.error.is_none()
}

/// The switch at `rect` in the top bar: three positions, the chosen one latched.
pub fn switch(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    if !switch_shows(cx.vm) {
        return;
    }
    let view = cx.vm.picture.alpha_view;
    let names = AlphaView::ALL.map(AlphaView::label);
    let chosen = AlphaView::ALL.iter().position(|v| *v == view);
    let third = rect.width() / 3.0;
    let pressed = at(ui, rect, |ui| {
        Segments::new(ui.scope_id().with("alpha_switch"), &names)
            .widths(&[third; 3])
            .chosen(chosen)
            .show(ui)
    });
    if let Some(i) = pressed {
        cx.actions.push(Action::SetAlphaView(AlphaView::ALL[i]));
    }
}

/// "ALPHA VIEW: KEY".
pub fn notice_text(view: AlphaView) -> String {
    format!("{}: {}", labels::ALPHA_VIEW, view.label())
}

fn notice_id() -> Id {
    Id::NULL.with("alpha_view_notice")
}

/// The notice, centered over the picture just above the transport band. The band is full of
/// controls and hides by itself, so the notice sits above it.
fn notice(ui: &Ui, view: AlphaView) {
    let window = ui.ctx().content_rect();
    let font = font(&theme::LABEL);
    let galley = ui
        .painter()
        .layout_no_wrap(notice_text(view), font, theme::now().text);
    let size = vec2(galley.size().x + 2.0 * theme::SPACE_5, theme::CONTROL_H);
    let bottom = window.bottom() - theme::TRANSPORT_BAND_HEIGHT - theme::SPACE_5;
    let rect = Rect::from_min_size(
        pos2(window.center().x - size.x / 2.0, bottom - size.y),
        size,
    );
    Area::new(ui.scope_id().with("alpha_view_notice"))
        .order(Order::Foreground)
        .fixed_pos(rect.min)
        .pivot(Align2::LEFT_TOP)
        .interactable(false)
        .show(ui.ctx(), |ui| {
            let painter = ui.painter();
            painter.rect_filled(rect, theme::RADIUS_CONTROL, theme::now().surface_overlay);
            border(
                painter,
                rect,
                theme::RADIUS_CONTROL as u8,
                theme::now().edge,
            );
            painter.galley(
                rect.center() - galley.size() / 2.0,
                galley,
                theme::now().text,
            );
        });
}

fn fit(area: Rect, aspect: f32) -> Rect {
    if aspect <= 0.0 || area.width() <= 0.0 || area.height() <= 0.0 {
        return area;
    }
    let size = if area.width() / area.height() > aspect {
        vec2(area.height() * aspect, area.height())
    } else {
        vec2(area.width(), area.width() / aspect)
    };
    Rect::from_center_size(area.center(), size)
}

/// Where the picture goes in `area` for `view`. SPLIT gives the fill rect, then the key rect,
/// each letterboxed in its half.
pub fn video_rects(area: Rect, aspect: f32, view: AlphaView) -> Vec<Rect> {
    match view {
        AlphaView::Fill | AlphaView::Key => vec![fit(area, aspect)],
        AlphaView::Split => {
            let mid = area.center().x;
            let left = Rect::from_min_max(area.min, pos2(mid, area.bottom()));
            let right = Rect::from_min_max(pos2(mid, area.top()), area.max);
            vec![fit(left, aspect), fit(right, aspect)]
        }
    }
}

/// The A key goes to the next view from anywhere, as the meters read 1 to 0. In fullscreen the
/// top bar is hidden, so a short notice names the new view.
pub fn show(ui: &mut Ui, cx: &mut Cx, _picture: Rect) {
    let now = ui.input(|i| i.time);
    let covered = cx.vm.settings_open || cx.vm.drop.is_some();
    let key = !ui.ctx().egui_wants_keyboard_input()
        && ui.input(|i| i.modifiers.is_none() && i.key_pressed(Key::A));
    if key && switch_shows(cx.vm) && !covered {
        let next = cx.vm.picture.alpha_view.next();
        cx.actions.push(Action::SetAlphaView(next));
        if cx.vm.fullscreen {
            ui.ctx()
                .data_mut(|d| d.insert_temp(notice_id(), (next, now)));
        }
    }
    let shown: Option<(AlphaView, f64)> = ui.ctx().data(|d| d.get_temp(notice_id()));
    match shown {
        Some((view, at)) if cx.vm.fullscreen && switch_shows(cx.vm) && now - at < NOTICE_S => {
            notice(ui, view);
            ui.ctx()
                .request_repaint_after_secs((NOTICE_S - (now - at)) as f32);
        }
        Some(_) => ui
            .ctx()
            .data_mut(|d| d.remove::<(AlphaView, f64)>(notice_id())),
        None => {}
    }
}
