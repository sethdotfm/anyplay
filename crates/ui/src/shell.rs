//! The regions of SPEC 7.2 at the sizes of DESIGN.md, and the view state the UI keeps.

use crate::action::Action;
use crate::empty;
use crate::labels;
use crate::model::{EventKind, Mode, Session, Tab, ViewModel};
use crate::panels::{
    alarm_sidebar, alpha_view, drop_overlay, error_text, fact_strip, loudness, meters, tabs,
    timeline, top_bar, transport,
};
use crate::theme;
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
    /// The speed button's list of speeds.
    pub speed_menu: bool,
    /// A press on the speed button is held.
    pub speed_drag: Option<SpeedDrag>,
    /// Time (egui seconds) of a click on the speed button that waits for the double-click time.
    pub speed_click: Option<f64>,
    /// Pixels, as the operator dragged it. `None` is the default width. The window clamps it.
    pub right_width: Option<f32>,
    /// The meter section's height in pixels, as the operator dragged it. `None` shares the spare
    /// height equally. The window clamps it.
    pub meter_height: Option<f32>,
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

fn divider(ui: &Ui, from: Pos2, to: Pos2) {
    ui.painter()
        .line_segment([from, to], Stroke::new(theme::STROKE, theme::EDGE_SOFT));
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
            Stroke::new(theme::STROKE_THICK, theme::COLUMN_HANDLE_HOVER),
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
            Stroke::new(theme::STROKE_THICK, theme::METER_HANDLE_HOVER),
        );
    }
}

impl Shell {
    pub fn show(&mut self, ui: &mut Ui, vm: &ViewModel) -> Output {
        // The whole window, not the margin that a parent frame may leave around `ui`.
        let window = ui.ctx().content_rect();
        let regions = Regions::layout_with(
            window,
            self.view.right_width.unwrap_or(theme::RIGHT_COLUMN_WIDTH),
            self.view.meter_height,
        );
        let mut actions = Vec::new();
        let empty_state = vm.session == Session::Empty;
        let hovering = self.view.hovering_event.take();
        if hovering != self.view.hovered_event {
            self.view.hovered_event = hovering;
            ui.ctx().request_repaint();
        }
        let mut cx = Cx::new(vm, &mut self.view, &mut actions);

        ui.painter().rect_filled(window, 0.0, theme::SURFACE_BASE);

        // The top bar keeps its own enabled states, because OPEN and the settings work in the Empty state.
        fill(ui, regions.top_bar, theme::SURFACE_RAISED);
        // PANEL: top_bar
        let mut top = child_ui(ui, regions.top_bar, true);
        top_bar::show(&mut top, &mut cx, regions.top_bar);
        divider(
            ui,
            regions.top_bar.left_bottom(),
            regions.top_bar.right_bottom(),
        );

        fill(ui, regions.fact_strip, theme::SURFACE_RAISED);
        // PANEL: fact_strip
        let mut facts = child_ui(ui, regions.fact_strip, !empty_state);
        fact_strip::show(&mut facts, &mut cx, regions.fact_strip);
        divider(
            ui,
            regions.fact_strip.left_bottom(),
            regions.fact_strip.right_bottom(),
        );

        let picture_fill = if empty_state {
            theme::SURFACE_BASE
        } else {
            theme::AP_VIDEO_SURROUND
        };
        fill(ui, regions.picture, picture_fill);
        let mut picture = child_ui(ui, regions.picture, true);
        if empty_state {
            empty::show(&mut picture, &mut cx, regions.picture);
        } else {
            error_text::show(&mut picture, &mut cx, regions.picture);
            alpha_view::show(&mut picture, &mut cx, regions.picture);
        }

        // The other regions are disabled in the Empty state and keep their place.
        fill(ui, regions.alarms, theme::SURFACE_RAISED);
        // PANEL: alarm_sidebar
        let mut alarms = child_ui(ui, regions.alarms, !empty_state);
        alarm_sidebar::show(&mut alarms, &mut cx, regions.alarms);
        divider(
            ui,
            regions.alarms.right_top(),
            regions.alarms.right_bottom(),
        );

        fill(ui, regions.timeline, theme::SURFACE_RAISED);
        // PANEL: timeline
        let mut band = child_ui(ui, regions.timeline, !empty_state);
        timeline::show(&mut band, &mut cx, regions.timeline);
        divider(
            ui,
            regions.timeline.left_top(),
            regions.timeline.right_top(),
        );

        fill(ui, regions.transport, theme::SURFACE_RAISED);
        // PANEL: transport
        let mut band = child_ui(ui, regions.transport, !empty_state);
        transport::show(&mut band, &mut cx, regions.transport);
        divider(
            ui,
            regions.transport.left_top(),
            regions.transport.right_top(),
        );

        fill(ui, regions.right, theme::SURFACE_RAISED);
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

        Output {
            actions,
            picture_rect: regions.picture,
            video_rect: fit(regions.picture, vm.picture.aspect),
            regions,
        }
    }
}
