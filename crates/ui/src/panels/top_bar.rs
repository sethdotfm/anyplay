//! The top bar of SPEC 7.3: OPEN, CLOSE (EXIT with nothing open), name, summary, the caption
//! selector, ALPHA VIEW, SETTINGS, FULLSCREEN. The settings are in their own panel.

use crate::action::Action;
use crate::labels;
use crate::model::Session;
use crate::panels::{alpha_view, caption_menu, settings_panel, stream_panel};
use crate::shell::Cx;
use crate::theme;
use crate::widgets::button::{Button, Icon, Size, caret_button, caret_width, compact_width};
use crate::widgets::menu::{Item, Menu};
use crate::widgets::{Elide, at, elide, font};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Pos2, Rect, Sense, Ui, Vec2};

/// One line of text cut with an ellipsis at `width`.
fn line(
    ui: &Ui,
    text: &str,
    token: &theme::TextToken,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job =
        LayoutJob::single_section(text.to_owned(), TextFormat::simple(font(token), color));
    job.wrap.max_width = width.max(0.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

pub fn show(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    let h = theme::CONTROL_H;
    let cy = rect.center().y;
    let pad = theme::SPACE_5;
    let row = |x: f32, w: f32| Rect::from_min_size(Pos2::new(x, cy - h / 2.0), Vec2::new(w, h));
    let empty = cx.vm.session == Session::Empty;

    // Left end: OPEN, then CLOSE. CLOSE reads EXIT with nothing open and then quits this window.
    let open_w = caret_width(ui, labels::OPEN);
    let open = row(rect.left() + pad, open_w);
    if caret_button(ui, open, labels::OPEN, cx.view.open_menu, None) {
        cx.view.open_menu = !cx.view.open_menu;
    }
    // Before the menu, so the press that chooses OPEN STREAM is not a press outside the panel.
    stream_panel::show(ui, cx, open);
    if cx.view.open_menu {
        open_menu(ui, cx, open);
    }

    let (word, hover, action) = if empty {
        (labels::EXIT, theme::now().status_error, Action::Exit)
    } else {
        (labels::CLOSE, theme::now().status_warn, Action::Close)
    };
    let close_w = compact_width(ui, word);
    let close = row(open.right() + theme::SPACE_4, close_w);
    // Cmd+W closes the window, so only EXIT carries it.
    let key_exit = labels::shortcut(&[labels::modifier(), labels::KEY_W]);
    let mut button = Button::new(word).size(Size::Compact).hover_color(hover);
    if empty {
        button = button.key_hint(&key_exit);
    }
    if at(ui, close, |ui| button.show(ui).pressed) {
        cx.actions.push(action);
    }

    // The right end holds unlike controls, so the gap is wider than between OPEN and CLOSE.
    let gap = theme::SPACE_5;

    // FULLSCREEN, an icon in the corner. With nothing open there is nothing to show.
    let fullscreen_w = Size::Compact.height();
    let fullscreen = row(rect.right() - pad - fullscreen_w, fullscreen_w);
    let hint = format!("{}, {}", labels::KEY_F, labels::KEY_F11);
    if at(ui, fullscreen, |ui| {
        Button::new(labels::FULLSCREEN)
            .size(Size::Compact)
            .width(fullscreen_w)
            .icon(Icon::Fullscreen)
            .enabled(!empty)
            .key_hint(&hint)
            .show(ui)
            .pressed
    }) {
        cx.actions.push(Action::SetFullscreen(true));
    }

    // SETTINGS beside it. Its panel opens under it, out to the end of the bar.
    let settings_w = compact_width(ui, labels::SETTINGS);
    let settings = row(fullscreen.left() - gap - settings_w, settings_w);
    let settings_open = cx.view.settings_open;
    if at(ui, settings, |ui| {
        Button::new(labels::SETTINGS)
            .size(Size::Compact)
            .selected(settings_open)
            .show(ui)
            .pressed
    }) {
        cx.view.settings_open = !settings_open;
        cx.view.audio_output_open = false;
        cx.view.output_open = false;
    }
    settings_panel::show(ui, cx, settings, fullscreen.right());

    // ALPHA VIEW before SETTINGS, only for a track with alpha.
    let mut group = settings.left();
    if alpha_view::switch_shows(cx.vm) {
        let switch = row(
            settings.left() - gap - theme::ALPHA_VIEW_WIDTH,
            theme::ALPHA_VIEW_WIDTH,
        );
        alpha_view::switch(ui, cx, switch);
        group = switch.left();
    }

    // The caption selector beside it, only for a file with caption tracks.
    if caption_menu::shows(cx.vm) {
        let w = caption_menu::width(ui, cx.vm);
        let selector = row(group - gap - w, w);
        caption_menu::show(ui, cx, selector);
        group = selector.left();
    } else {
        cx.view.caption_menu = false;
    }
    let right = group - pad;

    // The name, summary and notice take the width that is left after CLOSE.
    let notice = cx.vm.top_bar.notice.clone();
    let notice_w = notice.as_ref().map_or(0.0, |n| {
        ui.painter()
            .layout_no_wrap(n.clone(), font(&theme::LABEL), theme::now().status_warn)
            .size()
            .x
            + pad
    });
    let end = name_and_summary(ui, cx, close.right() + pad, right - notice_w, cy);
    if let Some(n) = notice {
        let g = ui
            .painter()
            .layout_no_wrap(n, font(&theme::LABEL), theme::now().status_warn);
        let x = end.unwrap_or(close.right() - pad) + pad;
        ui.painter().galley(
            Pos2::new(x, cy - g.size().y / 2.0),
            g,
            theme::now().status_warn,
        );
    }
}

/// Returns the right edge of what it drew, or `None` with no name.
fn name_and_summary(ui: &mut Ui, cx: &mut Cx, left: f32, right: f32, cy: f32) -> Option<f32> {
    let top_bar = &cx.vm.top_bar;
    if top_bar.name.is_empty() {
        return None;
    }
    let avail = (right - left).max(0.0);
    let natural_name = ui
        .painter()
        .layout_no_wrap(
            top_bar.name.clone(),
            font(&theme::BUTTON),
            theme::now().text,
        )
        .size()
        .x;
    let natural_summary = top_bar.summary.as_ref().map_or(0.0, |s| {
        ui.painter()
            .layout_no_wrap(s.clone(), font(&theme::BODY), theme::now().text_muted)
            .size()
            .x
    });
    // Both at full width when they fit. Otherwise the name keeps up to 60 % and the summary the rest.
    let gap = if top_bar.summary.is_some() {
        theme::SPACE_5
    } else {
        0.0
    };
    let name_cap = if natural_name + gap + natural_summary <= avail {
        natural_name
    } else if top_bar.summary.is_some() {
        natural_name.min(avail * 0.6)
    } else {
        avail
    };
    let name = elide(
        ui,
        &top_bar.name,
        &theme::BUTTON,
        theme::now().text,
        name_cap,
        Elide::Middle,
    );
    let name_pos = Pos2::new(left, cy - name.size().y / 2.0);
    let name_rect = Rect::from_min_size(name_pos, name.size());
    ui.painter()
        .galley(name_pos, name.clone(), theme::now().text);
    if !top_bar.path.is_empty() {
        let id = ui.scope_id().with("name");
        ui.interact(name_rect, id, Sense::hover())
            .on_hover_text(&top_bar.path);
    }
    let mut end = name_rect.right();
    if let Some(summary) = &top_bar.summary {
        let x = name_rect.right() + theme::SPACE_5;
        let g = line(
            ui,
            summary,
            &theme::BODY,
            theme::now().text_muted,
            right - x,
        );
        end = x + g.size().x;
        ui.painter().galley(
            Pos2::new(x, cy - g.size().y / 2.0),
            g,
            theme::now().text_muted,
        );
    }
    Some(end)
}

/// The most recent files and recent streams that the OPEN menu lists.
pub const RECENT_FILES_IN_MENU: usize = 8;
pub const RECENT_STREAMS_IN_MENU: usize = 5;

/// OPEN FILE, OPEN CAMERA and OPEN STREAM under OPEN, then the recent files and streams
/// (SPEC 5.8, 7.3).
fn open_menu(ui: &mut Ui, cx: &mut Cx, anchor: Rect) {
    let files: Vec<(String, &std::path::Path)> = cx
        .vm
        .recent_files
        .iter()
        .take(RECENT_FILES_IN_MENU)
        .map(|p| {
            let name = p.file_name().map_or_else(
                || p.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            (name, p.as_path())
        })
        .collect();
    let streams: Vec<&String> = cx
        .vm
        .recent_streams
        .iter()
        .take(RECENT_STREAMS_IN_MENU)
        .collect();
    let mut items = vec![
        Item::new(labels::OPEN_FILE).key_hint(&cx.key_open_file),
        Item::new(labels::OPEN_CAMERA).key_hint(&cx.key_open_camera),
        Item::new(labels::OPEN_STREAM),
    ];
    let recent = files
        .iter()
        .map(|(name, _)| Item::new(name).detail(labels::FILE))
        .chain(
            streams
                .iter()
                .map(|url| Item::new(url).detail(labels::STREAM)),
        );
    items.extend(
        recent
            .enumerate()
            .map(|(i, item)| item.link().rule_above(i == 0)),
    );
    let out = Menu::new(ui.scope_id().with("open_menu"), anchor)
        .size(Size::Compact)
        .items(items)
        .show(ui);
    match out.chosen {
        Some(0) => cx.actions.push(Action::OpenFileDialog),
        Some(1) => cx.actions.push(Action::OpenCamera),
        Some(2) => cx.view.stream_form.open = true,
        Some(i) if i - 3 < files.len() => {
            cx.actions
                .push(Action::OpenFile(files[i - 3].1.to_path_buf()));
        }
        Some(i) => {
            // The saved URL has no passphrase or password, so the panel opens for the operator to add them.
            if let Some(url) = streams.get(i - 3 - files.len()) {
                cx.view.stream_form.use_url((*url).clone());
                cx.view.stream_form.open = true;
            }
        }
        None => {}
    }
    if out.chosen.is_some() || out.dismissed {
        cx.view.open_menu = false;
    }
}
