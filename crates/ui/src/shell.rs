//! The regions of SPEC 7.2 at the sizes of DESIGN.md, and the view state the UI keeps.

use crate::action::Action;
use crate::dock;
use crate::empty;
use crate::labels;
use crate::model::{EventKind, Session, Tab, ViewModel};
use crate::panels::{
    alpha_view, drop_overlay, error_text, fact_strip, guides, meters, picture, scope_overlay,
    shortcuts, source_panel, timeline, top_bar, transport, view_aids,
};
use crate::theme;
use crate::widgets::button::{Button, Icon, Size};
use crate::widgets::menu;
use crate::workspace::{Arranged, DockSide, Unit, Workspace, arrange};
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
    /// The readout tab that was chosen last. The panels and `app` set it, and the shell then
    /// brings that unit to the front wherever it is.
    pub tab: Tab,
    /// The value of `tab` that the workspace already shows.
    pub tab_shown: Tab,
    /// Where each unit is.
    pub workspace: Workspace,
    /// A unit that the pointer holds.
    pub dock_drag: Option<dock::Drag>,
    /// The unit that was in front before the last press on a tab strip. A drag that takes the
    /// pressed tab away puts it in front again.
    pub front_before: Option<Unit>,
    /// The windows of the floating units.
    pub floats: dock::Floats,
    /// Where the shell drew the alarms: the minimap goes under them.
    pub alarms_rect: Option<Rect>,
    pub find: String,
    pub open_menu: bool,
    /// The caption selector in the top bar.
    pub caption_menu: bool,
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
    /// The CAMERA panel.
    pub source: crate::panels::source_panel::SourceForm,
    /// The SETTINGS panel under the top bar.
    pub settings_open: bool,
    /// The AUDIO OUTPUT list in the SETTINGS panel.
    pub audio_output_open: bool,
    /// The OUTPUT list in the SETTINGS panel.
    pub output_open: bool,
    /// The LOUDNESS TARGET list in the SETTINGS panel.
    pub loudness_target_open: bool,
    /// The LOAD list of the LUT folder in the SETTINGS panel.
    pub lut_menu_open: bool,
    /// The help line of PORTABLE SETTINGS in the SETTINGS panel.
    pub portable_help_open: bool,
    /// The REPLACE list of the LUT row.
    pub lut_replace_open: bool,
    /// The factory LUT list of the LUT row.
    pub lut_more_open: bool,
    /// The shortcuts panel.
    pub shortcuts_open: bool,
    /// The AUDIO TRACK list.
    pub audio_track_open: bool,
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
    /// The session, the path and the `open_count` that `framing` belongs to.
    pub framing_for: Option<(Session, String, u64)>,
    /// Fullscreen: a press on PIN keeps the transport band.
    pub band_pinned: bool,
    /// Egui time of the last pointer move in fullscreen, and where the pointer was.
    pub last_move: f64,
    pub last_pointer: Option<Pos2>,
    pub was_fullscreen: bool,
    /// The meter overlay in fullscreen. The scope overlay's on and off is `vm.scopes.overlay`.
    pub meter_float: Floating,
    pub overlay_hidden: bool,
    pub scope_float: Floating,
    /// The scope overlay over the picture in the window. `None` until it moves or is sized: it
    /// starts at the bottom left. It keeps its own place, as the picture areas differ a lot.
    pub scope_float_window: Option<Floating>,
    /// The meter section's height in pixels, as the operator dragged it. `None` shares the spare
    /// height equally. The window clamps it.
    pub meter_height: Option<f32>,
    /// The timecode field of an IN or OUT cap, open on the timeline.
    pub cap_field: Option<crate::panels::timeline::CapField>,
    /// The OPEN STREAM panel under OPEN.
    pub stream_form: crate::panels::stream_panel::StreamForm,
}

impl ViewState {
    /// Makes a unit visible and remembers a tab as the chosen one. Returns whether the unit was
    /// hidden and moved.
    pub fn bring_to_front(&mut self, unit: Unit) -> bool {
        if let Unit::Tab(tab) = unit {
            self.tab = tab;
            self.tab_shown = tab;
        }
        self.workspace.reveal(unit)
    }

    /// Takes a change of `tab` from outside the shell.
    fn follow_tab(&mut self) -> bool {
        self.tab != self.tab_shown && self.bring_to_front(Unit::Tab(self.tab))
    }

    /// The unit is on the screen. Fullscreen has no docked units, only those in a window.
    pub fn shows(&self, unit: Unit, fullscreen: bool) -> bool {
        if fullscreen {
            self.workspace.is_floating(unit)
        } else if self.tab == self.tab_shown {
            self.workspace.is_visible(unit)
        } else {
            let mut next = self.clone();
            next.follow_tab();
            next.workspace.is_visible(unit)
        }
    }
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

/// The meter section height that shares the spare height equally with the tabs, for a right
/// column `right_height` tall. The layout uses it when the operator set no height.
pub fn default_meter_height(right_height: f32) -> f32 {
    let meters_min = meters::section_height(theme::METER_BAR_MIN_HEIGHT);
    let spare =
        (right_height - theme::LOUDNESS_SECTION_HEIGHT - meters_min - TABS_MIN_HEIGHT).max(0.0);
    meters_min + spare / 2.0
}

/// Pointer distance from the equal share inside which a drag lands on it, in px.
pub const METER_SNAP: f32 = 6.0;

/// The height a drag to `height` sets: `None` (the equal share) within `METER_SNAP` of it, else
/// the clamped height. The share is clamped too, so a short column never snaps outside its limits.
pub fn snap_meter_height(height: f32, right_height: f32) -> Option<f32> {
    let share = clamp_meter_height(default_meter_height(right_height), right_height);
    let clamped = clamp_meter_height(height, right_height);
    if (clamped - share).abs() <= METER_SNAP {
        None
    } else {
        Some(clamped)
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
    /// The default is left of the picture, from the fact strip down to the timeline band. A unit
    /// that is not docked has no area.
    pub alarms: Rect,
    pub picture: Rect,
    pub timeline: Rect,
    pub transport: Rect,
    pub right: Rect,
    /// The groups that hold METERS and LOUDNESS, and the first group with a tab.
    pub meters: Rect,
    pub loudness: Rect,
    pub tabs: Rect,
}

impl Regions {
    /// The default workspace, with the right column at its default width.
    pub fn of(window: Rect) -> Self {
        Self::layout(window, theme::RIGHT_COLUMN_WIDTH)
    }

    /// The regions with the right column `right_width` wide, clamped to the window.
    pub fn layout(window: Rect, right_width: f32) -> Self {
        Self::layout_with(window, right_width, None)
    }

    /// As `layout`, with the meter section at `meter_height` pixels when the operator set one.
    pub fn layout_with(window: Rect, right_width: f32, meter_height: Option<f32>) -> Self {
        arrange(
            window,
            &Workspace::default(),
            Some(right_width),
            meter_height,
        )
        .regions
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
    /// Fullscreen: the scope overlay, `None` while it is hidden.
    pub scope_overlay: Option<Rect>,
    /// A scope is on screen, so `app` must bin the displayed frame. False means no frame is read.
    pub scopes_wanted: bool,
    /// The scopes on screen, the only ones to bin, in the order of the name row.
    pub scope_kinds: Vec<anyplay_scopes::ScopeKind>,
}

/// The scopes that the SCOPES tab, a place of their own or the overlay shows. A hidden overlay
/// reads no frame, and fullscreen has no docked units, only those in their own window.
pub fn scope_kinds(vm: &ViewModel, view: &ViewState) -> Vec<anyplay_scopes::ScopeKind> {
    if !scope_overlay::has_picture(vm) {
        return Vec::new();
    }
    let fullscreen = vm.fullscreen && vm.session != Session::Empty;
    let tab = view.shows(Unit::Tab(Tab::Scopes), fullscreen);
    let overlay = scope_overlay::overlay_shows(vm);
    anyplay_scopes::ScopeKind::ALL
        .into_iter()
        .filter(|k| {
            let on = vm.scopes.is_on(*k);
            let own = !view.workspace.in_scopes_tab(*k) && view.shows(Unit::Scope(*k), fullscreen);
            own || on && (overlay || tab && view.workspace.in_scopes_tab(*k))
        })
        .collect()
}

pub fn scopes_wanted(vm: &ViewModel, view: &ViewState) -> bool {
    !scope_kinds(vm, view).is_empty()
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
/// The height follows the pointer itself, not the sum of its steps, so a drag past a limit and
/// back leaves no drift. A drag within `METER_SNAP` of the equal share lands on it.
fn meter_handle(ui: &Ui, cx: &mut Cx, regions: &Regions) {
    let y = regions.meters.bottom();
    let half = theme::METER_HANDLE_HEIGHT / 2.0;
    let rect = Rect::from_min_max(
        Pos2::new(regions.right.left(), y - half),
        Pos2::new(regions.right.right(), y + half),
    );
    let id = ui.scope_id().with("meter_handle");
    let response = ui.interact(rect, id, Sense::click_and_drag());
    // Where on the handle the press landed, so the divider does not jump to the pointer.
    let grab = id.with("grab");
    // The press origin, because egui starts the drag only after the pointer has moved a little.
    if response.drag_started()
        && let Some(p) = ui.input(|i| i.pointer.press_origin())
    {
        ui.ctx().data_mut(|d| d.insert_temp(grab, p.y - y));
    }
    let mut snapped = cx.view.meter_height.is_none();
    if response.double_clicked() {
        cx.view.meter_height = None;
        cx.actions.push(Action::SetMeterHeight(None));
    } else if response.dragged()
        && let Some(p) = response.interact_pointer_pos()
    {
        let offset = ui.ctx().data(|d| d.get_temp::<f32>(grab)).unwrap_or(0.0);
        let height = p.y - offset - regions.meters.top();
        let next = snap_meter_height(height, regions.right.height());
        snapped = next.is_none();
        if next != cx.view.meter_height {
            cx.view.meter_height = next;
            // The regions of this frame are already laid out, so draw the next one at once.
            ui.ctx().request_repaint();
        }
    }
    if response.drag_stopped() {
        cx.actions
            .push(Action::SetMeterHeight(cx.view.meter_height));
    }
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        // At the equal share the line is the full text color, so the operator sees the snap.
        let color = if response.dragged() && snapped {
            theme::now().text
        } else {
            theme::now().text_muted
        };
        ui.painter().line_segment(
            [
                Pos2::new(regions.right.left(), y),
                Pos2::new(regions.right.right(), y),
            ],
            Stroke::new(theme::STROKE_THICK, color),
        );
    }
}

/// The meters are on top of the right column with the tabs last, as in the default layout. Their
/// edge then snaps to the equal share, which is a share of that stack.
fn meter_share(arranged: &Arranged) -> bool {
    let right: Vec<&[Unit]> = arranged
        .groups
        .iter()
        .filter(|g| g.side == DockSide::Right)
        .map(|g| &g.units[..])
        .collect();
    matches!(
        right[..],
        [[Unit::Meters], [Unit::Loudness], [Unit::Tab(_), ..]]
    )
}

/// The units in windows of their own, last in the frame: each window is a pass of its own.
fn float_units(ui: &mut Ui, cx: &mut Cx) {
    dock::follow(ui, cx);
    // The meters read these keys, and here they are not in this window.
    if cx.view.workspace.is_floating(Unit::Meters) && cx.vm.session != Session::Empty {
        meters::solo_keys(ui, cx);
    }
    dock::floats(ui, cx);
}

/// The one Escape rule: closes the topmost open layer and nothing else. Top to bottom: the
/// timecode field of a cap, the shortcuts panel, the ANALYZE menu, the OPEN menu, the caption selector, the lists inside the settings panel, the
/// settings panel, the AUDIO TRACK list. Returns whether it closed one.
pub fn close_topmost(view: &mut ViewState) -> bool {
    if view.cap_field.take().is_some() {
        return true;
    }
    if view.source.escape() {
        return true;
    }
    let layers = [
        &mut view.shortcuts_open,
        &mut view.analyze_menu,
        &mut view.open_menu,
        &mut view.caption_menu,
        &mut view.audio_output_open,
        &mut view.output_open,
        &mut view.loudness_target_open,
        &mut view.lut_menu_open,
        &mut view.lut_replace_open,
        &mut view.lut_more_open,
        &mut view.settings_open,
        &mut view.audio_track_open,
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
        let mut actions = Vec::new();
        if self.view.follow_tab() {
            actions.push(Action::WorkspaceChanged);
        }
        let fullscreen = vm.fullscreen && vm.session != Session::Empty;
        // Its tab can go away with the list open.
        self.view.audio_track_open &= self.view.shows(Unit::Tab(Tab::Audio), fullscreen);
        let enter = menu::presence(ui.ctx(), motion_id(Motion::Enter), fullscreen);
        if fullscreen {
            return self.show_fullscreen(ui, vm, enter, actions);
        }
        self.view.was_fullscreen = false;
        let arranged = arrange(
            window,
            &self.view.workspace,
            self.view.right_width,
            self.view.meter_height,
        );
        let regions = arranged.regions;
        self.view.alarms_rect = Some(regions.alarms);
        // Taken before any panel draws, so a layer that closes is gone this frame and no panel acts on the press.
        // A unit that the pointer holds is above every layer.
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape))
            && (self.view.dock_drag.take().is_some() || close_topmost(&mut self.view))
        {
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
            view_aids::show(&mut picture, &mut cx, regions.picture);
            scope_overlay::show(&mut picture, &mut cx, regions.picture);
        }

        // The other regions are disabled in the Empty state and keep their place.

        // PANEL: alarm_sidebar, meters, loudness, tabs, timeline, transport
        // The order counts: at a fractional scale the fill of a region covers half of the line of
        // the one before it.
        let left = [DockSide::Left, DockSide::Top, DockSide::Bottom];
        dock::show(ui, &mut cx, &arranged, &left);
        dock::playback(ui, &mut cx, &arranged, !empty_state);

        dock::show(ui, &mut cx, &arranged, &[DockSide::Right]);
        // Over the regions they border, under the overlays.
        if arranged.side(DockSide::Right).width() >= theme::RIGHT_COLUMN_MIN_WIDTH {
            column_handle(ui, &mut cx, &regions, window);
        }
        let meters_done = meter_share(&arranged);
        if meters_done {
            meter_handle(ui, &mut cx, &regions);
        }
        dock::edges(ui, &mut cx, &arranged, meters_done);

        // Leaving fullscreen: the chrome fades back in over the black view.
        if enter > 0.0 {
            let scrim = theme::AP_FULLSCREEN_SURROUND.gamma_multiply(menu::fade(enter));
            for r in [
                regions.top_bar,
                regions.fact_strip,
                regions.timeline,
                regions.transport,
            ]
            .into_iter()
            .chain(arranged.sides)
            {
                fill(ui, r, scrim);
            }
        }
        dock::drag(ui, &mut cx, &arranged, window);

        // PANEL: drop_overlay
        drop_overlay::show(ui, &mut cx, window);
        // PANEL: shortcuts
        shortcuts::show(ui, &mut cx, window);
        source_panel_show(ui, &mut cx, &regions);
        float_units(ui, &mut cx);

        Output {
            actions,
            picture_rect: regions.picture,
            video_rect: fit(regions.picture, vm.picture.aspect),
            framing: self.view.framing,
            overlay: None,
            scope_overlay: None,
            scopes_wanted: scopes_wanted(vm, &self.view),
            scope_kinds: scope_kinds(vm, &self.view),
            regions,
        }
    }
}

/// The band hides this long after the last pointer move, and so does the pointer.
pub const BAND_HIDE_SECONDS: f64 = 2.0;
/// An overlay snaps to a corner when it is let go this close to it.
pub const OVERLAY_SNAP: f32 = 48.0;
/// The gap between the overlay's edge and its first and last content, the same as the mode row's
/// gap above its buttons in the column. HIDE, the mode row and the track brackets keep it.
pub const OVERLAY_INSET: f32 = (theme::METER_CONTROL_BAND - theme::CONTROL_H) / 2.0;
/// The strip of an overlay that moves it, and holds HIDE under the top inset.
pub const OVERLAY_HANDLE_H: f32 = OVERLAY_INSET + theme::CONTROL_H;
/// The meters start this far above the strip's bottom, so the mode row sits `SPACE_2` under HIDE.
const OVERLAY_BODY_OVERLAP: f32 = OVERLAY_INSET - theme::SPACE_2;
/// Added under the meters, which already keep `METER_BOTTOM_PAD` under the brackets.
const OVERLAY_BOTTOM: f32 = OVERLAY_INSET - theme::METER_BOTTOM_PAD;
/// HIDE is a quiet text control, smaller than a button: the overlay is a tool, not a page.
const HIDE_WIDTH: f32 = 52.0;
const HIDE_HEIGHT: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub const ALL: [Corner; 4] = [
        Corner::TopLeft,
        Corner::TopRight,
        Corner::BottomLeft,
        Corner::BottomRight,
    ];

    /// The next corner clockwise.
    pub fn next(self) -> Corner {
        match self {
            Corner::TopLeft => Corner::TopRight,
            Corner::TopRight => Corner::BottomRight,
            Corner::BottomRight => Corner::BottomLeft,
            Corner::BottomLeft => Corner::TopLeft,
        }
    }
}

/// Where an overlay sits in fullscreen.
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

/// A press on an overlay's strip: where the pointer and the overlay were.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayDrag {
    pub origin: Pos2,
    pub from: Pos2,
}

/// One floating overlay in fullscreen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Floating {
    pub pos: OverlayPos,
    pub drag: Option<OverlayDrag>,
    /// Where the overlay was let go, while it glides into the corner it snapped to.
    pub settle: Option<Pos2>,
    /// As the operator sized it. `None` is the default size.
    pub size: Option<egui::Vec2>,
    pub resize: Option<OverlayResize>,
}

/// A press on an overlay's resize grip: where the pointer was, the size then, and the corner
/// that stays put.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayResize {
    pub origin: Pos2,
    pub from: egui::Vec2,
    pub anchor: Corner,
    pub fixed: Pos2,
}

fn left(c: Corner) -> bool {
    matches!(c, Corner::TopLeft | Corner::BottomLeft)
}

fn top(c: Corner) -> bool {
    matches!(c, Corner::TopLeft | Corner::TopRight)
}

/// The corner of the overlay that stays put while it is sized: the one toward the nearer edges.
pub fn resize_anchor(overlay: Rect, area: Rect) -> Corner {
    match (
        overlay.center().x < area.center().x,
        overlay.center().y < area.center().y,
    ) {
        (true, true) => Corner::TopLeft,
        (false, true) => Corner::TopRight,
        (true, false) => Corner::BottomLeft,
        (false, false) => Corner::BottomRight,
    }
}

fn corner_of(r: Rect, c: Corner) -> Pos2 {
    Pos2::new(
        if left(c) { r.left() } else { r.right() },
        if top(c) { r.top() } else { r.bottom() },
    )
}

/// An overlay size kept between `min` and what fits in `area` with the corner inset.
pub fn clamp_float_size(size: egui::Vec2, min: egui::Vec2, area: Rect) -> egui::Vec2 {
    let max = (area.size() - egui::Vec2::splat(2.0 * theme::SPACE_5)).max(min);
    size.clamp(min, max)
}

/// The smallest scope overlay for one scope: the scales still read.
pub const SCOPE_OVERLAY_MIN: egui::Vec2 = vec2(200.0, OVERLAY_HANDLE_H + 120.0);

/// The smallest scope overlay for `count` scopes side by side: the least size is per scope.
pub fn scope_overlay_min(count: usize) -> egui::Vec2 {
    vec2(
        SCOPE_OVERLAY_MIN.x * count.max(1) as f32,
        SCOPE_OVERLAY_MIN.y,
    )
}

impl Floating {
    /// An overlay of the default size in corner `c`.
    pub fn at(c: Corner) -> Self {
        Self {
            pos: OverlayPos::Corner(c),
            ..Self::default()
        }
    }

    pub fn corner(&self) -> Option<Corner> {
        match self.pos {
            OverlayPos::Corner(c) => Some(c),
            OverlayPos::Free(_) => None,
        }
    }
}

/// `want`, or the next corner clockwise when the other shown overlay holds `want`.
pub fn free_corner(want: Corner, taken: Option<Corner>) -> Corner {
    if taken == Some(want) {
        want.next()
    } else {
        want
    }
}

/// PIN, at the top right of the band's controls.
pub fn pin_rect(band: Rect) -> Rect {
    transport::band_controls(band).2
}

/// The FULLSCREEN button that leaves, under PIN.
pub fn band_leave_rect(band: Rect) -> Rect {
    transport::band_controls(band).3
}

/// METERS, left of PIN.
pub fn band_meters_rect(band: Rect) -> Rect {
    transport::band_controls(band).0
}

/// SCOPES, under METERS.
pub fn band_scopes_rect(band: Rect) -> Rect {
    transport::band_controls(band).1
}

/// Where an overlay may sit: the window above the transport band, so no corner is under it.
pub fn overlay_area(window: Rect) -> Rect {
    let lowest = window.bottom() - theme::TRANSPORT_BAND_HEIGHT;
    Rect::from_min_max(
        window.min,
        Pos2::new(window.right(), lowest.max(window.top())),
    )
}

/// How much of the fullscreen motion is on screen, 0 to 1 each. `enter` is the whole view
/// (the surround and the controls), and it runs back down while the window leaves fullscreen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FullscreenMotion {
    pub enter: f32,
    pub band: f32,
    pub overlay: f32,
    pub scope: f32,
}

#[derive(Hash, Clone, Copy, Debug)]
enum Motion {
    Enter,
    Band,
    Overlay,
    Scope,
    Pinned,
}

fn motion_id(motion: Motion) -> egui::Id {
    egui::Id::NULL.with(motion)
}

pub fn fullscreen_motion(ctx: &egui::Context) -> FullscreenMotion {
    FullscreenMotion {
        enter: menu::presence_value(ctx, motion_id(Motion::Enter)),
        band: menu::presence_value(ctx, motion_id(Motion::Band)),
        overlay: menu::presence_value(ctx, motion_id(Motion::Overlay)),
        scope: menu::presence_value(ctx, motion_id(Motion::Scope)),
    }
}

/// Fullscreen controls travel this many times the menu slide, from their own edge.
const EDGE_SLIDE: f32 = 4.0;

/// The overlay for `channels` channels: as wide as its bars need, up to the column width.
pub fn overlay_size(area: Rect, channels: usize) -> egui::Vec2 {
    let width =
        meters::content_width(channels).min(theme::RIGHT_COLUMN_WIDTH.min(area.width() / 2.0));
    vec2(
        width,
        OVERLAY_HANDLE_H - OVERLAY_BODY_OVERLAP
            + meters::section_height(theme::METER_BAR_MIN_HEIGHT)
            + OVERLAY_BOTTOM,
    )
}

/// Where the meters go inside the overlay: under the strip, with the bottom inset.
pub fn overlay_body(overlay: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(
            overlay.left(),
            overlay.top() + OVERLAY_HANDLE_H - OVERLAY_BODY_OVERLAP,
        ),
        Pos2::new(overlay.right(), overlay.bottom() - OVERLAY_BOTTOM),
    )
}

/// The scope overlay of `count` scopes: the windowed overlay's scopes, under the strip.
pub fn scope_overlay_size(area: Rect, count: usize) -> egui::Vec2 {
    vec2(
        scope_overlay::default_width(count, area.width()),
        OVERLAY_HANDLE_H + scope_overlay::OVERLAY_HEIGHT,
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

/// An overlay of `size` inside `area`. A free position is kept inside the area.
pub fn float_rect(area: Rect, size: egui::Vec2, pos: OverlayPos) -> Rect {
    let min = match pos {
        OverlayPos::Corner(c) => corner_min(area, size, c),
        OverlayPos::Free(p) => Pos2::new(
            p.x.clamp(area.left(), (area.right() - size.x).max(area.left())),
            p.y.clamp(area.top(), (area.bottom() - size.y).max(area.top())),
        ),
    };
    Rect::from_min_size(min, size)
}

/// The meter overlay inside `area`.
pub fn overlay_rect(area: Rect, pos: OverlayPos, channels: usize) -> Rect {
    float_rect(area, overlay_size(area, channels), pos)
}

/// The scope overlay of `count` scopes inside `area`.
pub fn scope_rect(area: Rect, pos: OverlayPos, count: usize) -> Rect {
    float_rect(area, scope_overlay_size(area, count), pos)
}

/// The windowed scope overlay's float: where the operator left it, else the bottom left.
pub fn window_scope_float(view: &ViewState) -> Floating {
    view.scope_float_window
        .unwrap_or_else(|| Floating::at(Corner::BottomLeft))
}

/// The least size of the windowed scope overlay in `picture`: per scope, but never more than
/// the picture holds, so the overlay stays inside it.
pub fn window_scope_min(picture: Rect, count: usize) -> egui::Vec2 {
    let room = (picture.size() - egui::Vec2::splat(2.0 * theme::SPACE_5)).max(egui::Vec2::ZERO);
    scope_overlay_min(count).min(room)
}

/// Where the windowed scope overlay of `count` scopes is in `picture`, once it has settled.
pub fn window_scope_rect(picture: Rect, view: &ViewState, count: usize) -> Rect {
    let float = window_scope_float(view);
    let min = window_scope_min(picture, count);
    let size = clamp_float_size(
        float.size.unwrap_or(scope_overlay_size(picture, count)),
        min,
        picture,
    );
    float_rect(picture, size, float.pos)
}

/// Where an overlay of `size` stays when it is let go with its top left at `min`: in the nearest
/// corner if it is within `OVERLAY_SNAP` of it, else where it is. A corner that the other
/// overlay holds (`taken`) passes it on to the next free one.
pub fn snap_float(area: Rect, size: egui::Vec2, min: Pos2, taken: Option<Corner>) -> OverlayPos {
    Corner::ALL
        .into_iter()
        .map(|c| (c, (corner_min(area, size, c) - min).length()))
        .filter(|(_, d)| *d <= OVERLAY_SNAP)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(OverlayPos::Free(min), |(c, _)| {
            OverlayPos::Corner(free_corner(c, taken))
        })
}

/// The meter overlay's snap, with no other overlay in a corner.
pub fn snap_overlay(area: Rect, min: Pos2, channels: usize) -> OverlayPos {
    snap_float(area, overlay_size(area, channels), min, None)
}

fn overlay_header(overlay: Rect) -> Rect {
    Rect::from_min_size(overlay.min, vec2(overlay.width(), OVERLAY_HANDLE_H))
}

/// HIDE, at the right end of an overlay's strip.
pub fn overlay_hide(overlay: Rect) -> Rect {
    let h = overlay_header(overlay);
    // Inset like the mode row: its right edge lines up with the fader's.
    Rect::from_min_size(
        Pos2::new(
            h.right() - theme::SPACE_5 - HIDE_WIDTH,
            h.top() + OVERLAY_INSET + (theme::CONTROL_H - HIDE_HEIGHT) / 2.0,
        ),
        vec2(HIDE_WIDTH, HIDE_HEIGHT),
    )
}

/// The grip that sizes the overlay: on the bottom edge (the top holds the strip and HIDE), at
/// the side that faces the middle of the area. A drag toward the middle grows the overlay, so
/// an overlay in any corner has room to grow.
pub fn overlay_resize_grip(overlay: Rect, area: Rect) -> Rect {
    let s = theme::SPACE_6;
    let x = if left(resize_anchor(overlay, area)) {
        overlay.right() - s
    } else {
        overlay.left()
    };
    Rect::from_min_size(Pos2::new(x, overlay.bottom() - s), egui::Vec2::splat(s))
}

/// The part of the strip that moves the overlay.
pub fn overlay_handle(overlay: Rect) -> Rect {
    let h = overlay_header(overlay);
    Rect::from_min_max(h.min, Pos2::new(overlay_hide(overlay).left(), h.bottom()))
}

/// A popup of the timeline or the input bar opens toward the middle of the window: below `band`
/// when PLAYBACK is at the top. By geometry, so fullscreen needs no rule of its own.
pub fn opens_below(ctx: &egui::Context, band: Rect) -> bool {
    band.height() > 0.0 && band.center().y < ctx.content_rect().center().y
}

impl Regions {
    /// The whole PLAYBACK unit. Windowed only: fullscreen has its own band.
    pub fn playback(&self) -> Rect {
        self.timeline.union(self.transport)
    }

    /// Fullscreen: the picture takes the window, and the transport band lies over its bottom edge.
    /// `pinned` (0 to 1) lifts the picture's bottom edge to the band's top, so a pinned band
    /// covers no video.
    pub fn fullscreen(window: Rect, pinned: f32) -> Self {
        let none = Rect::from_min_size(window.min, egui::Vec2::ZERO);
        let band_top = (window.bottom() - theme::TRANSPORT_BAND_HEIGHT).max(window.top());
        let picture_bottom =
            window.bottom() + (band_top - window.bottom()) * pinned.clamp(0.0, 1.0);
        Self {
            top_bar: none,
            fact_strip: none,
            alarms: none,
            picture: Rect::from_min_max(window.min, Pos2::new(window.right(), picture_bottom)),
            timeline: none,
            transport: Rect::from_min_max(Pos2::new(window.left(), band_top), window.max),
            right: none,
            meters: none,
            loudness: none,
            tabs: none,
        }
    }
}

/// F, F11 and Cmd+Ctrl+F (macOS) toggle fullscreen. Escape leaves it.
fn fullscreen_keys(ui: &Ui, cx: &mut Cx) {
    if cx.vm.session == Session::Empty || crate::focus::typing(ui.ctx()) {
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
    /// The picture and the transport band, with the meters and the scope floating over the
    /// picture. The band and the overlays are foreground areas, because the picture is painted in
    /// a layer over the shell. `enter` is the presence of the whole view: the surround fades from
    /// the window's own color to black while the band and the overlays slide in.
    fn show_fullscreen(
        &mut self,
        ui: &mut Ui,
        vm: &ViewModel,
        enter: f32,
        mut actions: Vec<Action>,
    ) -> Output {
        let window = ui.ctx().content_rect();
        self.view.dock_drag = None;
        self.view.alarms_rect = None;
        // They do not show here, and an open SETTINGS would hold the picture.
        self.view.settings_open = false;
        self.view.shortcuts_open = false;
        let now = ui.input(|i| i.time);
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let view = &mut self.view;
        if !view.was_fullscreen || pointer != view.last_pointer {
            view.last_move = now;
        }
        view.was_fullscreen = true;
        view.last_pointer = pointer;
        let pinned = ui.ctx().animate_bool_with_time(
            motion_id(Motion::Pinned),
            view.band_pinned,
            theme::MENU_OPEN_S,
        );
        let mut regions = Regions::fullscreen(window, pinned);
        // Before the fullscreen keys, so Esc closes the panel or the list and keeps fullscreen.
        if (self.view.source.open || self.view.audio_track_open)
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            && !self.view.source.escape()
        {
            self.view.audio_track_open = false;
        }
        let mut cx = Cx::new(vm, &mut self.view, &mut actions);
        fullscreen_keys(ui, &mut cx);
        if !crate::focus::typing(ui.ctx())
            && ui.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::M))
        {
            cx.view.overlay_hidden = !cx.view.overlay_hidden;
        }
        scope_overlay::key(ui, &mut cx);

        let surround = theme::now()
            .surface_base
            .lerp_to_gamma(theme::AP_FULLSCREEN_SURROUND, menu::fade(enter));
        ui.painter().rect_filled(window, 0.0, surround);
        let mut picture = child_ui(ui, regions.picture, true);
        error_text::show(&mut picture, &mut cx, regions.picture);
        picture::show(&mut picture, &mut cx, regions.picture);
        alpha_view::show(&mut picture, &mut cx, regions.picture);
        view_aids::show(&mut picture, &mut cx, regions.picture);

        let over_band = pointer.is_some_and(|p| regions.transport.contains(p));
        let band_on = cx.view.source.open
            || cx.view.band_pinned
            || over_band
            || now - cx.view.last_move < BAND_HIDE_SECONDS;
        let layout = transport::band_layout(ui, regions.transport, vm.session == Session::Live);
        if let Some(t) = layout.timeline {
            regions.timeline = t;
        }
        let band_p = menu::presence(ui.ctx(), motion_id(Motion::Band), band_on);
        if band_p > 0.0 {
            band(ui, &mut cx, regions.transport, &layout, band_p, band_on);
        }

        // Only a shown overlay holds a corner. When both show in one corner, the scope moves on.
        let meters_on = overlay_on(cx.view);
        let scope_on = scope_overlay::overlay_shows(vm);
        let meter_corner = cx.view.meter_float.corner().filter(|_| meters_on);
        let scope_corner = cx.view.scope_float.corner().filter(|_| scope_on);
        if let Some(c) = scope_corner {
            cx.view.scope_float.pos = OverlayPos::Corner(free_corner(c, meter_corner));
        }
        let scope_corner = cx.view.scope_float.corner().filter(|_| scope_on);
        let meters_p = menu::presence(ui.ctx(), motion_id(Motion::Overlay), meters_on);
        let overlay = (meters_p > 0.0)
            .then(|| meter_overlay(ui, &mut cx, window, meters_p, meters_on, scope_corner))
            .filter(|_| meters_on);
        let scope_p = menu::presence(ui.ctx(), motion_id(Motion::Scope), scope_on);
        let scope = (scope_p > 0.0)
            .then(|| scope_float(ui, &mut cx, window, scope_p, scope_on, meter_corner))
            .filter(|_| scope_on);

        pointer_hide(
            ui,
            &mut cx,
            now,
            pointer,
            band_on.then_some(regions.transport),
            [overlay, scope],
        );
        drop_overlay::show(ui, &mut cx, window);
        source_panel_show(ui, &mut cx, &regions);
        float_units(ui, &mut cx);
        Output {
            actions,
            picture_rect: regions.picture,
            video_rect: fit(regions.picture, vm.picture.aspect),
            regions,
            framing: self.view.framing,
            overlay,
            scope_overlay: scope,
            scopes_wanted: scopes_wanted(vm, &self.view),
            scope_kinds: scope_kinds(vm, &self.view),
        }
    }
}

fn source_panel_show(ui: &mut Ui, cx: &mut Cx, regions: &Regions) {
    let anchor = if cx.view.source.from_bar() {
        regions.timeline
    } else {
        let top = regions.top_bar;
        // Under OPEN, which starts at the left end of the top bar.
        Rect::from_min_size(
            top.min + vec2(theme::SPACE_5, 0.0),
            vec2(
                crate::widgets::button::caret_width(ui, labels::OPEN),
                top.height(),
            ),
        )
    };
    source_panel::show(ui, cx, anchor);
}

/// The meter overlay shows. Meters in a window of their own are already there to see.
fn overlay_on(view: &ViewState) -> bool {
    !view.overlay_hidden && !view.workspace.is_floating(Unit::Meters)
}

/// The pointer hides with the band's timer, unless it is on a control or holds a press. Last in
/// the frame, because the widgets under it set their own cursor first.
fn pointer_hide(
    ui: &Ui,
    cx: &mut Cx,
    now: f64,
    pointer: Option<Pos2>,
    band: Option<Rect>,
    overlays: [Option<Rect>; 2],
) {
    let idle = now - cx.view.last_move;
    if idle < BAND_HIDE_SECONDS {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(BAND_HIDE_SECONDS - idle));
        return;
    }
    let busy = ui.input(|i| i.pointer.any_down())
        || cx.view.scrub.is_some()
        || cx.view.meter_float.drag.is_some()
        || cx.view.scope_float.drag.is_some();
    let on_control = pointer.is_some_and(|p| {
        band.is_some_and(|b| b.contains(p)) || overlays.iter().flatten().any(|r| r.contains(p))
    });
    if !busy && !on_control {
        ui.ctx().set_cursor_icon(CursorIcon::None);
    }
}

/// The controls fade and slide with `presence`. While `on` is false they only fade out and take
/// no input.
fn band(ui: &mut Ui, cx: &mut Cx, rect: Rect, layout: &transport::Band, presence: f32, on: bool) {
    let off = vec2(0.0, menu::slide(presence) * EDGE_SLIDE);
    let rect = rect.translate(off);
    let opacity = menu::fade(presence);
    let pinned = cx.view.band_pinned;
    let meters_shown = overlay_on(cx.view);
    let meters_float = cx.view.workspace.is_floating(Unit::Meters);
    let scope_shown = cx.vm.scopes.overlay;
    let has_picture = scope_overlay::has_picture(cx.vm);
    let leave_hint = format!(
        "{}, {}, {}",
        labels::KEY_F,
        labels::KEY_F11,
        labels::KEY_ESCAPE
    );
    egui::Area::new(ui.scope_id().with("band"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .show(ui.ctx(), |ui| {
            if !on {
                ui.disable();
            }
            ui.set_opacity(opacity);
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
            if let Some(t) = layout.timeline {
                let t = t.translate(off);
                let mut line = child_ui(ui, t, true);
                timeline::show_with(&mut line, cx, t, true);
            }
            let small = |ui: &mut Ui, r: Rect, button: Button| {
                crate::widgets::at(ui, r.translate(off), |ui| {
                    button.size(Size::Compact).width(r.width()).show(ui).pressed
                })
            };
            if small(
                ui,
                layout.meters,
                Button::new(labels::METER_OVERLAY)
                    .selected(meters_shown)
                    .enabled(!meters_float)
                    .key_hint(labels::KEY_M),
            ) {
                cx.view.overlay_hidden = meters_shown;
            }
            if small(
                ui,
                layout.scopes,
                Button::new(labels::SCOPE_OVERLAY)
                    .selected(scope_shown && has_picture)
                    .enabled(has_picture)
                    .key_hint(labels::KEY_S),
            ) {
                cx.actions.push(Action::SetScopeOverlay(!scope_shown));
            }
            if small(
                ui,
                layout.pin,
                Button::new(labels::PIN)
                    .icon(Icon::Pin)
                    .selected(pinned)
                    .help(labels::HELP_PIN),
            ) {
                cx.view.band_pinned = !pinned;
            }
            if small(
                ui,
                layout.leave,
                Button::new(labels::FULLSCREEN)
                    .icon(Icon::FullscreenLeave)
                    .key_hint(&leave_hint),
            ) {
                cx.actions.push(Action::SetFullscreen(false));
            }
        });
}

/// The drag affordance dots, 6 columns by 2 rows, centered on the whole overlay's width, not on
/// the strip left of HIDE.
fn grip_dots(ui: &Ui, overlay: Rect, handle: Rect, color: Color32) {
    let gap = 5.0;
    let c = Pos2::new(overlay.center().x, handle.center().y);
    for i in -2..=3 {
        for j in [-1.0f32, 1.0] {
            let at = Pos2::new(c.x + (i as f32 - 0.5) * gap, c.y + j * gap / 2.0);
            ui.painter().circle_filled(at, 1.0, color);
        }
    }
}

/// Three rows of dots in a triangle in the grip's outer bottom corner: the sign of a corner that
/// sizes.
fn resize_dots(ui: &Ui, grip: Rect, on_right: bool, color: Color32) {
    let gap = 4.0;
    let inset = theme::SPACE_2;
    let (corner, dir) = if on_right {
        (Pos2::new(grip.right() - inset, grip.bottom() - inset), -1.0)
    } else {
        (Pos2::new(grip.left() + inset, grip.bottom() - inset), 1.0)
    };
    for row in 0..3 {
        for col in 0..=row {
            let at = corner + vec2(dir * col as f32 * gap, -((2 - row) as f32) * gap);
            ui.painter().circle_filled(at, 1.0, color);
        }
    }
}

/// The meters, with no tabs and no loudness. Returns where the overlay is, before the slide
/// offset of its fade.
fn meter_overlay(
    ui: &mut Ui,
    cx: &mut Cx,
    window: Rect,
    presence: f32,
    on: bool,
    taken: Option<Corner>,
) -> Rect {
    let area = overlay_area(window);
    let channels = cx.vm.audio.channels.len();
    let spec = FloatSpec {
        id: ui.scope_id().with("overlay"),
        size: overlay_size(area, channels),
        // The default is already as compact as the meters lay out, so it is also the floor.
        min: overlay_size(area, channels),
        presence,
        on,
    };
    let mut float = cx.view.meter_float;
    let (rect, hide) = floating(
        ui,
        cx,
        window,
        area,
        &spec,
        &mut float,
        taken,
        |ui, cx, body| {
            let body = overlay_body(body);
            let mut meters_ui = child_ui(ui, body, true);
            meters::show(&mut meters_ui, cx, body);
        },
    );
    cx.view.meter_float = float;
    if hide {
        cx.view.overlay_hidden = true;
    }
    rect
}

/// The scopes under an overlay's strip, with the meters' side and bottom inset.
fn scope_body(ui: &mut Ui, cx: &mut Cx, overlay: Rect, id: egui::Id) {
    let body = Rect::from_min_max(
        overlay.min + vec2(OVERLAY_INSET, OVERLAY_HANDLE_H),
        overlay.max - vec2(OVERLAY_INSET, OVERLAY_INSET),
    );
    let mut scope_ui = child_ui(ui, body, true);
    scope_overlay::paint_body(&mut scope_ui, cx.vm, body, id.with("tex"));
}

/// The fullscreen scope overlay, in the same frame as the meters.
fn scope_float(
    ui: &mut Ui,
    cx: &mut Cx,
    window: Rect,
    presence: f32,
    on: bool,
    taken: Option<Corner>,
) -> Rect {
    let area = overlay_area(window);
    let id = ui.scope_id().with("scope_overlay");
    let spec = FloatSpec {
        id,
        size: scope_overlay_size(area, cx.vm.scopes.kinds.len()),
        min: scope_overlay_min(cx.vm.scopes.kinds.len()),
        presence,
        on,
    };
    let mut float = cx.view.scope_float;
    let (rect, hide) = floating(
        ui,
        cx,
        window,
        area,
        &spec,
        &mut float,
        taken,
        |ui, cx, o| scope_body(ui, cx, o, id),
    );
    cx.view.scope_float = float;
    if hide {
        cx.actions.push(Action::SetScopeOverlay(false));
    }
    rect
}

/// The scope overlay over the picture in the window: the same frame as in fullscreen, kept
/// inside `picture`, with its own place and size. Returns where it is.
pub fn scope_float_window(ui: &mut Ui, cx: &mut Cx, picture: Rect) -> Rect {
    let count = cx.vm.scopes.kinds.len();
    let id = ui.scope_id().with("scope_overlay_window");
    let spec = FloatSpec {
        id,
        size: scope_overlay_size(picture, count),
        min: window_scope_min(picture, count),
        presence: 1.0,
        on: true,
    };
    let mut float = window_scope_float(cx.view);
    let (rect, hide) = floating(
        ui,
        cx,
        picture,
        picture,
        &spec,
        &mut float,
        None,
        |ui, cx, o| scope_body(ui, cx, o, id),
    );
    cx.view.scope_float_window = Some(float);
    if hide {
        cx.actions.push(Action::SetScopeOverlay(false));
    }
    rect
}

struct FloatSpec {
    id: egui::Id,
    /// The default size, and the smallest the operator can make it.
    size: egui::Vec2,
    min: egui::Vec2,
    presence: f32,
    on: bool,
}

/// One floating overlay: a see-through panel with the overlay rim and shadow, a strip with grip
/// dots that drags it, a corner snap with a glide, a resize grip, and HIDE. It stays in `area`;
/// `window` sets the edge it slides from. `body` draws under the strip.
/// Returns where the overlay is, before the slide offset of its fade, and whether HIDE was pressed.
///
/// The drag is read before the area is placed, so the panel is under the pointer in the same frame.
#[allow(clippy::too_many_arguments)]
fn floating(
    ui: &mut Ui,
    cx: &mut Cx,
    window: Rect,
    area: Rect,
    spec: &FloatSpec,
    float: &mut Floating,
    taken: Option<Corner>,
    body: impl FnOnce(&mut Ui, &mut Cx, Rect),
) -> (Rect, bool) {
    let FloatSpec {
        id,
        size: default_size,
        min,
        presence,
        on,
    } = *spec;
    let layer = egui::LayerId::new(egui::Order::Foreground, id);
    let ctx = ui.ctx().clone();
    let settle_id = id.with("settle");
    let mut size = clamp_float_size(float.size.unwrap_or(default_size), min, area);
    let mut rect = float_rect(area, size, float.pos);
    let (pressed, down, latest, origin) = ctx.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.latest_pos(),
            i.pointer.press_origin(),
        )
    });
    if on {
        let press = origin.filter(|o| pressed && ctx.layer_id_at(*o) == Some(layer));
        if float.drag.is_none()
            && float.resize.is_none()
            && let Some(o) = press
        {
            if overlay_resize_grip(rect, area).contains(o) {
                let anchor = resize_anchor(rect, area);
                float.resize = Some(OverlayResize {
                    origin: o,
                    from: size,
                    anchor,
                    fixed: corner_of(rect, anchor),
                });
                float.settle = None;
            } else if overlay_handle(rect).contains(o) {
                float.drag = Some(OverlayDrag {
                    origin: o,
                    from: rect.min,
                });
                float.settle = None;
            }
        }
        if let Some(r) = float.resize {
            if down {
                if let Some(now) = latest {
                    let d = now - r.origin;
                    let toward = vec2(
                        if left(r.anchor) { d.x } else { -d.x },
                        if top(r.anchor) { d.y } else { -d.y },
                    );
                    size = clamp_float_size(r.from + toward, min, area);
                    float.size = Some(size);
                    let min_x = if left(r.anchor) {
                        r.fixed.x
                    } else {
                        r.fixed.x - size.x
                    };
                    let min_y = if top(r.anchor) {
                        r.fixed.y
                    } else {
                        r.fixed.y - size.y
                    };
                    float.pos = OverlayPos::Free(Pos2::new(min_x, min_y));
                }
                rect = float_rect(area, size, float.pos);
            } else {
                float.resize = None;
                // The same snap as a drag, so a sized overlay keeps its corner.
                let at = float_rect(area, size, float.pos).min;
                float.pos = snap_float(area, size, at, taken);
                if matches!(float.pos, OverlayPos::Corner(_)) {
                    ctx.animate_value_with_time(settle_id, 0.0, 0.0);
                    float.settle = Some(at);
                }
                rect = float_rect(area, size, float.pos);
            }
        }
        if let Some(drag) = float.drag {
            if down {
                if let Some(now) = latest {
                    float.pos = OverlayPos::Free(drag.from + (now - drag.origin));
                }
                rect = float_rect(area, size, float.pos);
            } else {
                float.drag = None;
                let dropped = float_rect(area, size, float.pos).min;
                float.pos = snap_float(area, size, dropped, taken);
                if matches!(float.pos, OverlayPos::Corner(_)) {
                    // Seeds the settle animation at 0 so the last pixels glide.
                    ctx.animate_value_with_time(settle_id, 0.0, 0.0);
                    float.settle = Some(dropped);
                }
                rect = float_rect(area, size, float.pos);
            }
        }
    }
    if let Some(from) = float.settle {
        let t = ctx.animate_value_with_time(settle_id, 1.0, theme::MENU_OPEN_S);
        let to = float_rect(area, size, float.pos).min;
        rect = Rect::from_min_size(from + (to - from) * menu::fade(t), rect.size());
        if t >= 1.0 {
            float.settle = None;
        }
    }
    let dragging = float.drag.is_some();
    let resizing = float.resize.is_some();
    let anchor = float
        .resize
        .map_or_else(|| resize_anchor(rect, area), |r| r.anchor);
    // Fades and slides from the nearer of the top and bottom edges.
    let from_top = rect.center().y < window.center().y;
    let slide = menu::slide(presence) * EDGE_SLIDE * if from_top { -1.0 } else { 1.0 };
    let shown = rect.translate(vec2(0.0, slide));
    let handle = overlay_handle(shown);
    let hide = overlay_hide(shown);
    let hide_pressed = egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(shown.min)
        .show(&ctx, |ui| {
            if !on {
                ui.disable();
            }
            ui.set_opacity(menu::fade(presence));
            // The area is as big as its widgets. Taking the whole panel keeps the strip, where HIDE
            // is only drawn, and the resize grip inside the layer that the drag looks up.
            ui.allocate_rect(shown, Sense::hover());
            // First, so the body and the buttons on top of it win.
            ui.interact(shown, id.with("block"), Sense::click_and_drag());
            let radius = egui::CornerRadius::same(theme::RADIUS_PANEL as u8);
            let painter = ui.painter();
            painter.add(theme::now().overlay_shadow().as_shape(shown, radius));
            painter.rect(
                shown,
                radius,
                theme::now().surface_overlay.gamma_multiply(0.82),
                Stroke::new(theme::STROKE, theme::now().shadow_rim),
                egui::StrokeKind::Inside,
            );
            let grip = ui.interact(handle, id.with("handle"), Sense::drag());
            let hot = grip.hovered() || dragging;
            if dragging {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            } else if hot {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
            let dots = if dragging {
                theme::now().text
            } else if hot {
                theme::now().text_muted
            } else {
                theme::now().text_disabled
            };
            grip_dots(ui, shown, handle, dots);
            let hide_response = ui.interact(hide, id.with("hide"), Sense::click());
            let hide_pressed = hide_response.clicked();
            if hide_response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let (plate, ink) = if hide_response.is_pointer_button_down_on() {
                (Some(theme::now().surface_control), theme::now().text)
            } else if hide_response.hovered() {
                (Some(theme::now().surface_hover), theme::now().text)
            } else {
                (None, theme::now().text_muted)
            };
            let radius = egui::CornerRadius::same(theme::RADIUS_CONTROL as u8);
            if let Some(plate) = plate {
                ui.painter().rect_filled(hide, radius, plate);
            }
            let word = ui.painter().layout_no_wrap(
                labels::HIDE.to_owned(),
                crate::widgets::font(&theme::LABEL),
                ink,
            );
            ui.painter()
                .galley(hide.center() - word.size() / 2.0, word, ink);
            if hide_response.has_focus() {
                crate::widgets::focus_ring(ui, hide);
            }
            body(ui, cx, shown);
            // After the body, so the grip wins over what the body draws under it.
            let on_right = left(anchor);
            let sizer = overlay_resize_grip(rect, area).translate(shown.min - rect.min);
            let grip = ui.interact(sizer, id.with("resize"), Sense::click_and_drag());
            if grip.double_clicked() {
                float.size = None;
            }
            let hot = grip.hovered() || resizing;
            if hot {
                let nw_se = matches!(anchor, Corner::TopLeft | Corner::BottomRight);
                ui.ctx().set_cursor_icon(if nw_se {
                    CursorIcon::ResizeNwSe
                } else {
                    CursorIcon::ResizeNeSw
                });
            }
            let ink = if resizing {
                theme::now().text
            } else if hot {
                theme::now().text_muted
            } else {
                theme::now().text_disabled
            };
            resize_dots(ui, sizer, on_right, ink);
            hide_pressed
        })
        .inner;
    (rect, hide_pressed)
}
