//! False color and focus peaking (SPEC 7.20): their keys, their controls in the SCOPES tab and the
//! legend on the picture. `app` draws the aids themselves.

use crate::action::Action;
use crate::labels;
use crate::panels::{alpha_view, picture, scope_overlay};
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Size};
use crate::widgets::font;
use crate::widgets::segment::Segments;
use anyplay_scopes::{Aids, Band, PeakColor, Sensitivity};
use egui::{Color32, CornerRadius, Key, Rect, Ui, pos2, vec2};

/// Side of a legend swatch.
const SWATCH: f32 = 10.0;

/// The color that `app` paints a band in, and that the legend shows.
pub fn false_color(band: Band) -> Color32 {
    match band {
        Band::Crushed => theme::AP_FALSE_CRUSHED,
        Band::NearBlack => theme::AP_FALSE_NEAR_BLACK,
        Band::MidGray => theme::AP_FALSE_MID_GRAY,
        Band::Skin => theme::AP_FALSE_SKIN,
        Band::NearClip => theme::AP_FALSE_NEAR_CLIP,
        Band::Clipped => theme::AP_FALSE_CLIPPED,
    }
}

pub fn peak_color(color: PeakColor) -> Color32 {
    match color {
        PeakColor::Red => theme::AP_PEAK_RED,
        PeakColor::Green => theme::AP_PEAK_GREEN,
        PeakColor::Blue => theme::AP_PEAK_BLUE,
        PeakColor::Yellow => theme::AP_PEAK_YELLOW,
    }
}

fn band_name(band: Band) -> &'static str {
    match band {
        Band::Crushed => labels::IRE_CRUSHED,
        Band::NearBlack => labels::IRE_NEAR_BLACK,
        Band::MidGray => labels::IRE_MID_GRAY,
        Band::Skin => labels::IRE_SKIN,
        Band::NearClip => labels::IRE_NEAR_CLIP,
        Band::Clipped => labels::IRE_CLIPPED,
    }
}

/// The text of a legend entry, such as "SKIN 52-60".
pub fn band_text(band: Band) -> String {
    let (from, to) = band.ire();
    if to.is_finite() {
        format!("{} {from}-{to}", band_name(band))
    } else {
        format!("{} {from}+", band_name(band))
    }
}

fn color_name(color: PeakColor) -> &'static str {
    match color {
        PeakColor::Red => labels::PEAK_RED,
        PeakColor::Green => labels::PEAK_GREEN,
        PeakColor::Blue => labels::PEAK_BLUE,
        PeakColor::Yellow => labels::PEAK_YELLOW,
    }
}

fn sensitivity_name(s: Sensitivity) -> &'static str {
    match s {
        Sensitivity::Low => labels::PEAK_LOW,
        Sensitivity::Mid => labels::PEAK_MID,
        Sensitivity::High => labels::PEAK_HIGH,
    }
}

/// The two toggles, and the peaking choices while it is on.
pub fn controls(ui: &mut Ui, cx: &mut Cx) {
    let aids = cx.vm.picture.aids;
    let mut next = aids;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::SPACE_1;
        for (label, key, on, flag) in [
            (
                labels::FALSE_COLOR,
                labels::KEY_E,
                aids.false_color,
                &mut next.false_color,
            ),
            (
                labels::PEAKING,
                labels::KEY_P,
                aids.peaking,
                &mut next.peaking,
            ),
        ] {
            let pressed = Button::new(label)
                .size(Size::Compact)
                .selected(on)
                .key_hint(key)
                .show(ui)
                .pressed;
            if pressed {
                *flag = !on;
            }
        }
    });
    if aids.peaking {
        ui.add_space(theme::SPACE_2);
        ui.horizontal_wrapped(|ui| {
            let names = PeakColor::ALL.map(color_name);
            let chosen = PeakColor::ALL.iter().position(|c| *c == aids.color);
            if let Some(i) = Segments::new(ui.scope_id().with("peak_color"), &names)
                .chosen(chosen)
                .show(ui)
            {
                next.color = PeakColor::ALL[i];
            }
            ui.add_space(theme::SPACE_2);
            let names = Sensitivity::ALL.map(sensitivity_name);
            let chosen = Sensitivity::ALL.iter().position(|s| *s == aids.sensitivity);
            if let Some(i) = Segments::new(ui.scope_id().with("peak_sensitivity"), &names)
                .chosen(chosen)
                .show(ui)
            {
                next.sensitivity = Sensitivity::ALL[i];
            }
        });
    }
    if next != aids {
        cx.actions.push(Action::SetAids(next));
    }
}

/// E and P, and the legend over the video while false color is on.
pub fn show(ui: &mut Ui, cx: &mut Cx, area: Rect) {
    let p = &cx.vm.picture;
    if !scope_overlay::has_picture(cx.vm) || cx.vm.settings_open || cx.vm.drop.is_some() {
        return;
    }
    let pressed = |key| {
        !crate::focus::typing(ui.ctx()) && ui.input(|i| i.modifiers.is_none() && i.key_pressed(key))
    };
    let aids = Aids {
        false_color: p.aids.false_color != pressed(Key::E),
        peaking: p.aids.peaking != pressed(Key::P),
        ..p.aids
    };
    if aids != p.aids {
        cx.actions.push(Action::SetAids(aids));
    }
    if !p.aids.false_color {
        return;
    }
    let Some(video) = alpha_view::video_rects(area, p.aspect, p.alpha_view)
        .first()
        .copied()
    else {
        return;
    };
    legend(ui, video);
}

/// The bands in rows, centered at the top of `video`.
fn legend(ui: &Ui, video: Rect) {
    let painter = ui.ctx().layer_painter(picture::video_layer());
    let entries = Band::ALL.map(|b| {
        let galley =
            painter.layout_no_wrap(band_text(b), font(&theme::METER_SCALE), theme::now().text);
        let width = SWATCH + theme::SPACE_2 + galley.size().x;
        (b, galley, width)
    });
    let room = video.width() - 4.0 * theme::SPACE_2;
    let gap = theme::SPACE_4;
    let mut rows: Vec<(Vec<usize>, f32)> = Vec::new();
    for (i, (_, _, width)) in entries.iter().enumerate() {
        match rows.last_mut() {
            Some((row, used)) if *used + gap + width <= room => {
                row.push(i);
                *used += gap + width;
            }
            _ => rows.push((vec![i], *width)),
        }
    }
    let line = entries[0].1.size().y.max(SWATCH);
    let widest = rows.iter().map(|r| r.1).fold(0.0, f32::max);
    let size = vec2(
        widest + 2.0 * theme::SPACE_2,
        rows.len() as f32 * (line + theme::SPACE_1) + theme::SPACE_1,
    );
    let strip = Rect::from_min_size(
        pos2(
            video.center().x - size.x / 2.0,
            video.top() + theme::SPACE_2,
        ),
        size,
    );
    painter.rect_filled(strip, CornerRadius::ZERO, theme::now().surface_overlay);
    for (n, (row, used)) in rows.iter().enumerate() {
        let mut x = strip.center().x - used / 2.0;
        let y = strip.top() + theme::SPACE_1 + n as f32 * (line + theme::SPACE_1) + line / 2.0;
        for &i in row {
            let (band, galley, width) = &entries[i];
            let swatch = Rect::from_center_size(pos2(x + SWATCH / 2.0, y), vec2(SWATCH, SWATCH));
            painter.rect_filled(swatch, CornerRadius::ZERO, false_color(*band));
            painter.galley(
                pos2(x + SWATCH + theme::SPACE_2, y - galley.size().y / 2.0),
                galley.clone(),
                theme::now().text,
            );
            x += width + gap;
        }
    }
}
