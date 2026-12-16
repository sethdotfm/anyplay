//! The regions of SPEC 7.2 at the sizes of DESIGN.md, and the view state the UI keeps.

use crate::action::Action;
use crate::empty;
use crate::labels;
use crate::model::{EventKind, Mode, Session, Tab, ViewModel};
use crate::panels::{
    alarm_sidebar, alpha_view, drop_overlay, error_text, fact_strip, guides, loudness, meters,
    picture, scope_overlay, shortcuts, tabs, timeline, top_bar, transport,
};
use crate::theme;
use crate::widgets::button::{Button, Size};
use egui::{Align, Color32, CursorIcon, Layout, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, vec2};

/// The tab strip and the 180 px of tab content with their padding. Spare height above this and
/// the meter minimum is shared equally between the two.
pub const TABS_MIN_HEIGHT: f32 =
    theme::TAB_H + theme::TABS_CONTENT_MIN_HEIGHT + 2.0 * theme::SPACE_2;

/// The tab strip with the tab content at its drag minimum. The operator can pull the split down to here.
pub const TABS_DRAG_MIN_HEIGHT: f32 =
    theme::TAB_H + theme::TABS_CONTENT_DRAG_MIN_HEIGHT + 2.0 * theme::SPACE_2;

/// Names the events of one sidebar entry: the same kind and channel set. A timeline mark and a
/// sidebar entry link through it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventKey {
    pub kind: EventKind,
    pub channels: Vec<usize>,
}

/// State that belongs to the view, not to the session.
#[derive(Clone, Debug, Default)]
pub struct ViewState {
    pub tab: Tab,
    pub mode: Mode,
    pub find: String,
    pub open_menu: bool,
    /// The ANALYZE menu in the top bar.
    pub analyze_menu: bool,
    /// The event that the panels outline and fill this frame. It is last frame's `hovering_event`,
    /// so a panel drawn before the hovered one still agrees with it.
    pub hovered_event: Option<EventKey>,
    /// Set by the panel that has the pointer over an event this frame. `Shell::show` moves it to
    /// `hovered_event` at the start of the next frame.
    pub hovering_event: Option<EventKey>,
    /// A press on the timeline is held. The pointer drags the playhead until it lifts.
    pub scrub: Option<Scrub>,
    /// Last pointer position the model gave during a drag, kept because the hover has ended when the drop arrives.
    pub drop_pointer: Option<Pos2>,
    /// The open selector of the live input bar.
    pub live_open: Option<LiveSelector>,
    /// The SETTINGS panel under the top bar.
    pub settings_open: bool,
    /// The AUDIO OUTPUT list in the SETTINGS panel.
    pub audio_output_open: bool,
    /// The OUTPUT list in the SETTINGS panel.
    pub output_open: bool,
    /// The LOUDNESS TARGET list in the SETTINGS panel.
    pub loudness_target_open: bool,
    /// The shortcuts panel.
    pub shortcuts_open: bool,
    /// A press on the speed button is held.
    pub speed_drag: Option<SpeedDrag>,
    /// Time (egui seconds) of a click on the speed button that waits for the double-click time.
    pub speed_click: Option<f64>,
    /// Pixels, as the operator dragged it. `None` is the default width. The window clamps it.
    pub right_width: Option<f32>,
    /// Zoom and pan of the picture. Back to fit when a file opens.
    pub framing: picture::Framing,
    /// A press on the picture is held.
    pub picture_press: Option<picture::Press>,
    /// The session and path that `framing` belongs to.
    pub framing_for: Option<(Session, String)>,
    /// Fullscreen: a press on PIN keeps the transport band.
    pub band_pinned: bool,
    /// Egui time of the last pointer move in fullscreen, and where the pointer was.
    pub last_move: f64,
    pub last_pointer: Option<Pos2>,
    pub was_fullscreen: bool,
    pub overlay_pos: OverlayPos,
    pub overlay_hidden: bool,
    pub overlay_drag: Option<OverlayDrag>,
    /// The meter section's height in pixels, as the operator dragged it. `None` shares the spare
    /// height equally. The window clamps it.
    pub meter_height: Option<f32>,
    /// The timecode field of an IN or OUT cap, open on the timeline.
    pub cap_field: Option<crate::panels::timeline::CapField>,
}

/// The meter section height for a right column `right_height` tall: the bars keep their minimum
/// and the tab content keeps its drag minimum. A value that is not finite gives the minimum, and
/// a column too short for both keeps the meters' minimum.
pub fn clamp_meter_height(height: f32, right_height: f32) -> f32 {
    let min = meters::section_height(theme::METER_BAR_MIN_HEIGHT);
    let max = (right_height - theme::LOUDNESS_SECTION_HEIGHT - TABS_DRAG_MIN_HEIGHT).max(min);
    if height.is_finite() {
        height.clamp(min, max)
    } else {
        min
    }
}

/// The right column width for a window: from the minimum token to half the window, less if the
/// left column would drop below its minimum, and never wider than the window. A value that is
/// not finite is the default.
pub fn clamp_right_width(width: f32, window_width: f32) -> f32 {
    let width = if width.is_finite() {
        width
    } else {
        theme::RIGHT_COLUMN_WIDTH
    };
    let max = (window_width / 2.0)
        .min(window_width - theme::LEFT_COLUMN_MIN_WIDTH)
        .max(theme::RIGHT_COLUMN_MIN_WIDTH);
    width
        .clamp(theme::RIGHT_COLUMN_MIN_WIDTH, max)
        .min(window_width.max(0.0))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpeedDrag {
    pub origin: Pos2,
    /// Speed when the press started. The drag snaps it onto the 0.25x steps.
    pub from: f32,
    /// Travel passed the threshold, so the release is not a click.
    pub dragging: bool,
    /// Last speed sent, so that one step is sent once.
    pub sent: f32,
    /// The press closed the menu or reset the speed, so its release is not a click.
    pub consumed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveSelector {
    Video,
    Mode,
    Audio,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scrub {
    pub last: f64,
    pub moved: bool,
}

/// What a panel gets to draw and to answer with. Panels take the `Cx` and the rect of their region.
pub struct Cx<'a> {
    pub vm: &'a ViewModel,
    pub view: &'a mut ViewState,
    pub actions: &'a mut Vec<Action>,
    pub key_open_file: String,
    pub key_open_camera: String,
}

impl<'a> Cx<'a> {
    pub fn new(vm: &'a ViewModel, view: &'a mut ViewState, actions: &'a mut Vec<Action>) -> Self {
        let modifier = labels::modifier();
        Self {
            vm,
            view,
            actions,
            key_open_file: labels::shortcut(&[modifier, labels::KEY_O]),
            key_open_camera: labels::shortcut(&[modifier, labels::KEY_SHIFT, labels::KEY_O]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Regions {
    pub top_bar: Rect,
    /// Full width, under the top bar.
    pub fact_strip: Rect,
    /// Left of the picture, from the top bar down to the timeline band.
    pub alarms: Rect,
    pub picture: Rect,
    pub timeline: Rect,
    pub transport: Rect,
    pub right: Rect,
    /// The sections of the right column, top to bottom.
    pub meters: Rect,
    pub loudness: Rect,
    pub tabs: Rect,
}

impl Regions {
    /// The regions with the right column at its default width.
    pub fn of(window: Rect) -> Self {
        Self::layout(window, theme::RIGHT_COLUMN_WIDTH)
    }

    /// The regions with the right column `right_width` wide, clamped to the window.
    pub fn layout(window: Rect, right_width: f32) -> Self {
        Self::layout_with(window, right_width, None)
    }

    /// As `layout`, with the meter section at `meter_height` pixels when the operator set one.
    pub fn layout_with(window: Rect, right_width: f32, meter_height: Option<f32>) -> Self {
        let top_bar = Rect::from_min_size(window.min, vec2(window.width(), theme::TOP_BAR_HEIGHT));
        let fact_strip = Rect::from_min_size(
            top_bar.left_bottom(),
            vec2(window.width(), theme::FACT_STRIP_HEIGHT),
        );
        let body = Rect::from_min_max(fact_strip.left_bottom(), window.max);
        let right_width = clamp_right_width(right_width, body.width());
        let right = Rect::from_min_max(Pos2::new(body.right() - right_width, body.top()), body.max);
        let left = Rect::from_min_max(body.min, Pos2::new(right.left(), body.bottom()));
        let transport = Rect::from_min_max(
            Pos2::new(
                left.left(),
                (left.bottom() - theme::TRANSPORT_BAND_HEIGHT).max(left.top()),
            ),
            left.max,
        );
        let timeline = Rect::from_min_max(
            Pos2::new(
                left.left(),
                (transport.top() - theme::TIMELINE_BAND_HEIGHT).max(left.top()),
            ),
            Pos2::new(left.right(), transport.top()),
        );
        let alarms = Rect::from_min_max(
            left.min,
            Pos2::new(
                (left.left() + theme::ALARM_SIDEBAR_WIDTH).min(left.right()),
                timeline.top(),
            ),
        );
        let picture =
            Rect::from_min_max(alarms.right_top(), Pos2::new(left.right(), timeline.top()));
        // The mode row and the loudness band are fixed. Spare height goes half to the bars and half to the tabs.
        let meters_min = meters::section_height(theme::METER_BAR_MIN_HEIGHT);
        let spare =
            (right.height() - theme::LOUDNESS_SECTION_HEIGHT - meters_min - TABS_MIN_HEIGHT)
                .max(0.0);
        let meters_height = match meter_height {
            Some(h) => clamp_meter_height(h, right.height()),
            None => meters_min + spare / 2.0,
        }
        .min(right.height());
        let meters = Rect::from_min_size(right.min, vec2(right.width(), meters_height));
        let loudness = Rect::from_min_size(
            meters.left_bottom(),
            vec2(
                right.width(),
                theme::LOUDNESS_SECTION_HEIGHT.min(right.bottom() - meters.bottom()),
            ),
        );
        let tabs = Rect::from_min_max(loudness.left_bottom(), right.max);
        Self {
            top_bar,
            fact_strip,
            alarms,
            picture,
            timeline,
            transport,
            right,
            meters,
            loudness,
            tabs,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Output {
    pub actions: Vec<Action>,
    pub regions: Regions,
    /// Where `app` places the paint callback for the picture area.
    pub picture_rect: Rect,
    /// The picture area with the video letterboxed inside it.
    pub video_rect: Rect,
    /// Zoom and pan for the picture. `app` passes it to the player.
    pub framing: picture::Framing,
    /// Fullscreen: the meter overlay, `None` while it is hidden.
    pub overlay: Option<Rect>,
    /// A scope is on screen, so `app` must bin the displayed frame. False means no frame is read.
    pub scopes_wanted: bool,
}

/// Whether the SCOPES tab or the overlay shows a scope. A hidden overlay reads no frame.
pub fn scopes_wanted(vm: &ViewModel, view: &ViewState) -> bool {
    scope_overlay::has_picture(vm) && (view.tab == Tab::Scopes || scope_overlay::overlay_shows(vm))
}

#[derive(Default)]
pub struct Shell {
    pub view: ViewState,
}

fn fit(area: Rect, aspect: f32) -> Rect {
    if aspect <= 0.0 || area.width() <= 0.0 || area.height() <= 0.0 {
        return area;
    }
    let (w, h) = if area.width() / area.height() > aspect {
        (area.height() * aspect, area.height())
    } else {
        (area.width(), area.width() / aspect)
    };
    Rect::from_center_size(area.center(), vec2(w, h))
}

/// A child Ui over `rect`. A disabled region disables every widget in it.
pub fn child_ui(ui: &mut Ui, rect: Rect, enabled: bool) -> Ui {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    child.shrink_clip_rect(rect);
    if !enabled {
        child.disable();
    }
    child
}

fn fill(ui: &Ui, rect: Rect, color: Color32) {
    ui.painter().rect_filled(rect, 0.0, color);
}

/// The app paints the video in a Middle layer over the shell, so the outline goes in Foreground.
/// It sits outside the video rect and never covers a picture pixel. Zoomed, the picture fills
/// the region and the letterbox is picture, so there is no outline then.
fn video_outline(ui: &Ui, cx: &Cx, picture: Rect) {
    let p = &cx.vm.picture;
    if p.error.is_some() || cx.vm.settings_open || cx.vm.drop.is_some() || !cx.view.framing.is_fit()
    {
        return;
    }
    let view = if p.alpha {
        p.alpha_view
    } else {
        crate::model::AlphaView::Fill
    };
    let layer = egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::NULL.with("video_outline"),
    );
    let painter = ui.ctx().layer_painter(layer).with_clip_rect(picture);
    for video in alpha_view::video_rects(picture, p.aspect, view) {
        painter.rect_stroke(
            video,
            0.0,
            Stroke::new(theme::STROKE, theme::now().edge),
            egui::StrokeKind::Outside,
        );
    }
}

fn divider(ui: &Ui, from: Pos2, to: Pos2) {
    ui.painter().line_segment(
        [from, to],
        Stroke::new(theme::STROKE, theme::now().edge_soft),
    );
}

/// The drag handle on the right column's left edge. It works in every state, because it only moves the layout.
fn column_handle(ui: &Ui, cx: &mut Cx, regions: &Regions, window: Rect) {
    let x = regions.right.left();
    let half = theme::COLUMN_HANDLE_WIDTH / 2.0;
    let rect = Rect::from_min_max(
        Pos2::new(x - half, regions.right.top()),
        Pos2::new(x + half, regions.right.bottom()),
    );
    let response = ui.interact(
        rect,
        ui.scope_id().with("column_handle"),
        Sense::click_and_drag(),
    );
    if response.double_clicked() {
        cx.view.right_width = None;
        cx.actions
            .push(Action::SetRightWidth(theme::RIGHT_COLUMN_WIDTH));
    } else if let Some(p) = response
        .dragged()
        .then(|| response.interact_pointer_pos())
        .flatten()
    {
        cx.view.right_width = Some(clamp_right_width(window.right() - p.x, window.width()));
    }
    if let Some(width) = cx.view.right_width.filter(|_| response.drag_stopped()) {
        let width = clamp_right_width(width, window.width());
        cx.view.right_width = Some(width);
        cx.actions.push(Action::SetRightWidth(width));
    }
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        ui.painter().line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(theme::STROKE_THICK, theme::now().text_muted),
        );
    }
}

/// The drag handle under the meters. It only moves the layout, so it works in every state.
fn meter_handle(ui: &Ui, cx: &mut Cx, regions: &Regions) {
    let y = regions.meters.bottom();
    let half = theme::METER_HANDLE_HEIGHT / 2.0;
    let rect = Rect::from_min_max(
        Pos2::new(regions.right.left(), y - half),
        Pos2::new(regions.right.right(), y + half),
    );
    let response = ui.interact(
        rect,
        ui.scope_id().with("meter_handle"),
        Sense::click_and_drag(),
    );
    if response.double_clicked() {
        cx.view.meter_height = None;
        cx.actions.push(Action::SetMeterHeight(None));
    } else if response.dragged() {
        let height = regions.meters.height() + response.drag_delta().y;
        cx.view.meter_height = Some(clamp_meter_height(height, regions.right.height()));
    }
    if response.drag_stopped()
        && let Some(height) = cx.view.meter_height
    {
        cx.actions.push(Action::SetMeterHeight(Some(height)));
    }
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        ui.painter().line_segment(
            [
                Pos2::new(regions.right.left(), y),
                Pos2::new(regions.right.right(), y),
            ],
            Stroke::new(theme::STROKE_THICK, theme::now().text_muted),
        );
    }
}

/// The one Escape rule: closes the topmost open layer and nothing else. Top to bottom: the
/// timecode field of a cap, the shortcuts panel, the ANALYZE menu, the OPEN menu, the lists inside the settings panel, the
/// settings panel. Returns whether it closed one.
pub fn close_topmost(view: &mut ViewState) -> bool {
    if view.cap_field.take().is_some() {
        return true;
    }
    let layers = [
        &mut view.shortcuts_open,
        &mut view.analyze_menu,
        &mut view.open_menu,
        &mut view.audio_output_open,
        &mut view.output_open,
        &mut view.loudness_target_open,
        &mut view.settings_open,
    ];
    layers
        .into_iter()
        .find(|l| **l)
        .map(|l| *l = false)
        .is_some()
}

impl Shell {
    pub fn show(&mut self, ui: &mut Ui, vm: &ViewModel) -> Output {
        theme::begin_frame(ui);
        // The whole window, not the margin that a parent frame may leave around `ui`.
        let window = ui.ctx().content_rect();
        let regions = Regions::layout_with(
            window,
            self.view.right_width.unwrap_or(theme::RIGHT_COLUMN_WIDTH),
            self.view.meter_height,
        );
        if vm.fullscreen && vm.session != Session::Empty {
            return self.show_fullscreen(ui, vm);
        }
        self.view.was_fullscreen = false;
        let mut actions = Vec::new();
        // Taken before any panel draws, so a layer that closes is gone this frame and no panel acts on the press.
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) && close_topmost(&mut self.view) {
            ui.ctx()
                .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        }
        let empty_state = vm.session == Session::Empty;
        let hovering = self.view.hovering_event.take();
        if hovering != self.view.hovered_event {
            self.view.hovered_event = hovering;
            ui.ctx().request_repaint();
        }
        let mut cx = Cx::new(vm, &mut self.view, &mut actions);
        fullscreen_keys(ui, &mut cx);

        ui.painter()
            .rect_filled(window, 0.0, theme::now().surface_base);

        // The top bar keeps its own enabled states, because OPEN and the settings work in the Empty state.
        fill(ui, regions.top_bar, theme::now().surface_raised);
        // PANEL: top_bar
        let mut top = child_ui(ui, regions.top_bar, true);
        top_bar::show(&mut top, &mut cx, regions.top_bar);
        divider(
            ui,
            regions.top_bar.left_bottom(),
            regions.top_bar.right_bottom(),
        );

        fill(ui, regions.fact_strip, theme::now().surface_raised);
        // PANEL: fact_strip
        let mut facts = child_ui(ui, regions.fact_strip, !empty_state);
        fact_strip::show(&mut facts, &mut cx, regions.fact_strip);
        divider(
            ui,
            regions.fact_strip.left_bottom(),
            regions.fact_strip.right_bottom(),
        );

        let picture_fill = if empty_state {
            theme::now().surface_base
        } else {
            theme::AP_VIDEO_SURROUND
        };
        fill(ui, regions.picture, picture_fill);
        let mut picture = child_ui(ui, regions.picture, true);
        if empty_state {
            cx.view.framing = picture::Framing::default();
            cx.view.framing_for = None;
            empty::show(&mut picture, &mut cx, regions.picture);
        } else {
            error_text::show(&mut picture, &mut cx, regions.picture);
            picture::show(&mut picture, &mut cx, regions.picture);
            alpha_view::show(&mut picture, &mut cx, regions.picture);
            guides::show(&mut picture, &mut cx, regions.picture);
            scope_overlay::show(&mut picture, &mut cx, regions.picture);
            video_outline(ui, &cx, regions.picture);
        }

        // The other regions are disabled in the Empty state and keep their place.
        fill(ui, regions.alarms, theme::now().surface_raised);
        // PANEL: alarm_sidebar
        let mut alarms = child_ui(ui, regions.alarms, !empty_state);
        alarm_sidebar::show(&mut alarms, &mut cx, regions.alarms);
        divider(
            ui,
            regions.alarms.right_top(),
            regions.alarms.right_bottom(),
        );

        fill(ui, regions.timeline, theme::now().surface_raised);
        // PANEL: timeline
        let mut band = child_ui(ui, regions.timeline, !empty_state);
        timeline::show(&mut band, &mut cx, regions.timeline);
        divider(
            ui,
            regions.timeline.left_top(),
            regions.timeline.right_top(),
        );

        fill(ui, regions.transport, theme::now().surface_raised);
        // PANEL: transport
        let mut band = child_ui(ui, regions.transport, !empty_state);
        transport::show(&mut band, &mut cx, regions.transport);
        divider(
            ui,
            regions.transport.left_top(),
            regions.transport.right_top(),
        );

        fill(ui, regions.right, theme::now().surface_raised);
        // PANEL: meters, loudness, tabs
        let mut column = child_ui(ui, regions.right, !empty_state);
        meters::show(&mut column, &mut cx, regions.meters);
        divider(
            ui,
            regions.meters.left_bottom(),
            regions.meters.right_bottom(),
        );
        loudness::show(&mut column, &mut cx, regions.loudness);
        divider(
            ui,
            regions.loudness.left_bottom(),
            regions.loudness.right_bottom(),
        );
        tabs::show(&mut column, &mut cx, regions.tabs);
        divider(ui, regions.right.left_top(), regions.right.left_bottom());
        // Over the regions it borders, under the overlays.
        column_handle(ui, &mut cx, &regions, window);
        meter_handle(ui, &mut cx, &regions);

        // PANEL: drop_overlay
        drop_overlay::show(ui, &mut cx, window);
        // PANEL: shortcuts
        shortcuts::show(ui, &mut cx, window);

        Output {
            actions,
            picture_rect: regions.picture,
            video_rect: fit(regions.picture, vm.picture.aspect),
            framing: self.view.framing,
            overlay: None,
            scopes_wanted: scopes_wanted(vm, &self.view),
            regions,
        }
    }
}

/// The band hides this long after the last pointer move.
pub const BAND_HIDE_SECONDS: f64 = 2.0;
/// The overlay snaps to a corner when it is let go this close to it.
pub const OVERLAY_SNAP: f32 = 48.0;
/// The strip of the meter overlay that moves it, and holds HIDE.
pub const OVERLAY_HANDLE_H: f32 = theme::CONTROL_H;
const PIN_WIDTH: f32 = 72.0;
const HIDE_WIDTH: f32 = 72.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Where the meter overlay sits in fullscreen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OverlayPos {
    Corner(Corner),
    /// The top left of the overlay, as the operator let it go.
    Free(Pos2),
}

impl Default for OverlayPos {
    fn default() -> Self {
        OverlayPos::Corner(Corner::TopLeft)
    }
}

/// A press on the overlay's strip: where the pointer and the overlay were.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayDrag {
    pub origin: Pos2,
    pub from: Pos2,
}

/// The pin button, hanging over the right end of the transport band in fullscreen.
pub fn pin_rect(band: Rect) -> Rect {
    Rect::from_min_size(
        Pos2::new(
            band.right() - theme::SPACE_5 - PIN_WIDTH,
            band.top() - theme::CONTROL_H - theme::SPACE_3,
        ),
        vec2(PIN_WIDTH, theme::CONTROL_H),
    )
}

pub fn overlay_size(area: Rect) -> egui::Vec2 {
    vec2(
        theme::RIGHT_COLUMN_WIDTH.min(area.width() / 2.0),
        OVERLAY_HANDLE_H + meters::section_height(theme::METER_BAR_MIN_HEIGHT),
    )
}

fn corner_min(area: Rect, size: egui::Vec2, corner: Corner) -> Pos2 {
    let inset = theme::SPACE_5;
    let (left, top) = (area.left() + inset, area.top() + inset);
    let (right, bottom) = (
        area.right() - inset - size.x,
        area.bottom() - inset - size.y,
    );
    match corner {
        Corner::TopLeft => Pos2::new(left, top),
        Corner::TopRight => Pos2::new(right, top),
        Corner::BottomLeft => Pos2::new(left, bottom),
        Corner::BottomRight => Pos2::new(right, bottom),
    }
}

/// The overlay inside `area`. A free position is kept inside the window.
pub fn overlay_rect(area: Rect, pos: OverlayPos) -> Rect {
    let size = overlay_size(area);
    let min = match pos {
        OverlayPos::Corner(c) => corner_min(area, size, c),
        OverlayPos::Free(p) => Pos2::new(
            p.x.clamp(area.left(), (area.right() - size.x).max(area.left())),
            p.y.clamp(area.top(), (area.bottom() - size.y).max(area.top())),
        ),
    };
    Rect::from_min_size(min, size)
}

/// Where the overlay stays when it is let go with its top left at `min`: in the nearest corner if
/// it is within `OVERLAY_SNAP` of that corner, else where it is.
pub fn snap_overlay(area: Rect, min: Pos2) -> OverlayPos {
    let size = overlay_size(area);
    [
        Corner::TopLeft,
        Corner::TopRight,
        Corner::BottomLeft,
        Corner::BottomRight,
    ]
    .into_iter()
    .map(|c| (c, (corner_min(area, size, c) - min).length()))
    .filter(|(_, d)| *d <= OVERLAY_SNAP)
    .min_by(|a, b| a.1.total_cmp(&b.1))
    .map_or(OverlayPos::Free(min), |(c, _)| OverlayPos::Corner(c))
}

fn overlay_header(overlay: Rect) -> Rect {
    Rect::from_min_size(overlay.min, vec2(overlay.width(), OVERLAY_HANDLE_H))
}

/// HIDE, at the right end of the overlay's strip.
pub fn overlay_hide(overlay: Rect) -> Rect {
    let h = overlay_header(overlay);
    Rect::from_min_size(
        Pos2::new(h.right() - theme::SPACE_2 - HIDE_WIDTH, h.top()),
        vec2(HIDE_WIDTH, OVERLAY_HANDLE_H),
    )
}

/// The part of the strip that moves the overlay.
pub fn overlay_handle(overlay: Rect) -> Rect {
    let h = overlay_header(overlay);
    Rect::from_min_max(h.min, Pos2::new(overlay_hide(overlay).left(), h.bottom()))
}

impl Regions {
    /// Fullscreen: the picture takes the window, and the transport band lies over its bottom edge.
    pub fn fullscreen(window: Rect) -> Self {
        let none = Rect::from_min_size(window.min, egui::Vec2::ZERO);
        Self {
            top_bar: none,
            fact_strip: none,
            alarms: none,
            picture: window,
            timeline: none,
            transport: Rect::from_min_max(
                Pos2::new(
                    window.left(),
                    (window.bottom() - theme::TRANSPORT_BAND_HEIGHT).max(window.top()),
                ),
                window.max,
            ),
            right: none,
            meters: none,
            loudness: none,
            tabs: none,
        }
    }
}

/// F, F11 and Cmd+Ctrl+F (macOS) toggle fullscreen. Escape leaves it.
fn fullscreen_keys(ui: &Ui, cx: &mut Cx) {
    if cx.vm.session == Session::Empty || ui.ctx().egui_wants_keyboard_input() {
        return;
    }
    let toggle = ui.input(|i| {
        i.events.iter().any(|e| match e {
            egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } => match key {
                egui::Key::F => {
                    modifiers.is_none()
                        || (modifiers.mac_cmd
                            && modifiers.ctrl
                            && !modifiers.alt
                            && !modifiers.shift)
                }
                egui::Key::F11 => modifiers.is_none(),
                _ => false,
            },
            _ => false,
        })
    });
    let escape =
        cx.vm.fullscreen && ui.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::Escape));
    if escape {
        cx.actions.push(Action::SetFullscreen(false));
    } else if toggle {
        cx.actions.push(Action::SetFullscreen(!cx.vm.fullscreen));
    }
}

impl Shell {
    /// The picture and the transport band, with the meters floating over the picture. The band and
    /// the overlay are foreground areas, because the picture is painted in a layer over the shell.
    fn show_fullscreen(&mut self, ui: &mut Ui, vm: &ViewModel) -> Output {
        let window = ui.ctx().content_rect();
        let regions = Regions::fullscreen(window);
        let mut actions = Vec::new();
        let now = ui.input(|i| i.time);
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let view = &mut self.view;
        if !view.was_fullscreen || pointer != view.last_pointer {
            view.last_move = now;
        }
        view.was_fullscreen = true;
        view.last_pointer = pointer;
        let mut cx = Cx::new(vm, &mut self.view, &mut actions);
        fullscreen_keys(ui, &mut cx);
        if !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::M))
        {
            cx.view.overlay_hidden = !cx.view.overlay_hidden;
        }

        ui.painter()
            .rect_filled(window, 0.0, theme::AP_FULLSCREEN_SURROUND);
        let mut picture = child_ui(ui, regions.picture, true);
        error_text::show(&mut picture, &mut cx, regions.picture);
        picture::show(&mut picture, &mut cx, regions.picture);
        alpha_view::show(&mut picture, &mut cx, regions.picture);

        let over_band = pointer.is_some_and(|p| regions.transport.contains(p));
        let band_on =
            cx.view.band_pinned || over_band || now - cx.view.last_move < BAND_HIDE_SECONDS;
        if band_on {
            if !cx.view.band_pinned && !over_band {
                let left = BAND_HIDE_SECONDS - (now - cx.view.last_move);
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.0)));
            }
            band(ui, &mut cx, regions.transport);
        }

        let overlay = (!cx.view.overlay_hidden).then(|| meter_overlay(ui, &mut cx, window));
        Output {
            actions,
            picture_rect: regions.picture,
            video_rect: fit(regions.picture, vm.picture.aspect),
            regions,
            framing: self.view.framing,
            overlay,
            // Minimal fullscreen draws no scope, so no frame is binned.
            scopes_wanted: false,
        }
    }
}

fn band(ui: &mut Ui, cx: &mut Cx, rect: Rect) {
    egui::Area::new(ui.scope_id().with("band"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(ui.ctx(), |ui| {
            // First, so the controls on top of it win, and a press on the bare band is not a click on the picture.
            ui.interact(
                rect,
                ui.scope_id().with("band_block"),
                Sense::click_and_drag(),
            );
            fill(ui, rect, theme::now().surface_raised);
            divider(ui, rect.left_top(), rect.right_top());
            let mut band = child_ui(ui, rect, true);
            transport::show(&mut band, cx, rect);
        });
    let pin = pin_rect(rect);
    let pinned = cx.view.band_pinned;
    let pressed = egui::Area::new(ui.scope_id().with("pin"))
        .order(egui::Order::Foreground)
        .fixed_pos(pin.min)
        .show(ui.ctx(), |ui| {
            crate::widgets::at(ui, pin, |ui| {
                Button::new(labels::PIN)
                    .size(Size::Compact)
                    .width(PIN_WIDTH)
                    .selected(pinned)
                    .show(ui)
                    .pressed
            })
        })
        .inner;
    if pressed {
        cx.view.band_pinned = !pinned;
    }
}

/// The meters, with no tabs and no loudness, over a see-through panel. It moves by its strip and
/// snaps to a corner. Returns where it is.
fn meter_overlay(ui: &mut Ui, cx: &mut Cx, window: Rect) -> Rect {
    let mut rect = overlay_rect(window, cx.view.overlay_pos);
    let handle = overlay_handle(rect);
    let hide = overlay_hide(rect);
    let id = ui.scope_id().with("overlay");
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(ui.ctx(), |ui| {
            // First, so the meters and the buttons on top of it win.
            ui.interact(rect, id.with("block"), Sense::click_and_drag());
            ui.painter().rect_filled(
                rect,
                theme::RADIUS_PANEL,
                theme::now().surface_overlay.gamma_multiply(0.82),
            );
            let grip = ui.interact(handle, id.with("handle"), Sense::drag());
            if grip.hovered() || grip.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
            let hide_pressed = crate::widgets::at(ui, hide, |ui| {
                Button::new(labels::HIDE)
                    .size(Size::Compact)
                    .width(HIDE_WIDTH)
                    .show(ui)
                    .pressed
            });
            if hide_pressed {
                cx.view.overlay_hidden = true;
            }
            let body = Rect::from_min_max(Pos2::new(rect.left(), handle.bottom()), rect.max);
            let mut meters_ui = child_ui(ui, body, true);
            meters::show(&mut meters_ui, cx, body);
            if grip.is_pointer_button_down_on() {
                let latest = ui.input(|i| i.pointer.latest_pos());
                let origin = ui.input(|i| i.pointer.press_origin());
                if let (Some(now), Some(origin)) = (latest, origin) {
                    let drag = *cx.view.overlay_drag.get_or_insert(OverlayDrag {
                        origin,
                        from: rect.min,
                    });
                    let min = drag.from + (now - drag.origin);
                    cx.view.overlay_pos = OverlayPos::Free(min);
                    rect = overlay_rect(window, cx.view.overlay_pos);
                }
            } else if cx.view.overlay_drag.take().is_some()
                && let OverlayPos::Free(min) = cx.view.overlay_pos
            {
                cx.view.overlay_pos =
                    snap_overlay(window, overlay_rect(window, OverlayPos::Free(min)).min);
                rect = overlay_rect(window, cx.view.overlay_pos);
            }
        });
    rect
}
